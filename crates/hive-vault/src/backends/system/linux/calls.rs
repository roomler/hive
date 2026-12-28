//! The calls of the bus that the store makes, each of which blocks its thread until the answer
//! came. `zbus` has asynchronous calls alone, and [`zbus::block_on`] runs each of them on a runtime
//! that it keeps for the process, whose own threads read the bus between two calls.
//!
//! What stands here builds with the versions 5 and 6 of `zbus`: the names that version 6 gave anew
//! ([`Value`] and those beside it) and the steps of a builder ([`Step`]) are all in which they differ.

use std::pin::Pin;

use serde::Serialize;
use zbus::export::futures_core::Stream;
use zbus::message::Message;
use zbus::proxy::{CacheProperties, SignalStream};
#[allow(deprecated, reason = "version 6 has it under another name as well")]
use zbus::zvariant::{self, DynamicDeserialize, DynamicType};
use zbus::{AsyncDrop as _, block_on, message, proxy};

/// A value of any type.
#[allow(deprecated, reason = "version 6 has it under another name as well")]
pub(super) type Value<'a> = zvariant::Value<'a>;
#[allow(deprecated, reason = "version 6 has it under another name as well")]
pub(super) type OwnedValue = zvariant::OwnedValue;
/// The path of an object.
#[allow(deprecated, reason = "version 6 has it under another name as well")]
pub(super) type ObjectPath<'a> = zvariant::ObjectPath<'a>;
#[allow(deprecated, reason = "version 6 has it under another name as well")]
pub(super) type OwnedObjectPath = zvariant::OwnedObjectPath;

/// A step of a builder of `zbus`, or a value that one of its versions has at once. Version 5 gives a
/// `Result` at each step, and version 6 the builder, which says at its end what is wrong.
pub(super) trait Step {
    /// What the step gives.
    type Made;

    /// What the step gave, or why it did not.
    fn step(self) -> zbus::Result<Self::Made>;
}

impl<T> Step for zbus::Result<T> {
    type Made = T;

    fn step(self) -> Self {
        self
    }
}

impl Step for zbus::connection::Builder<'_> {
    type Made = Self;

    fn step(self) -> zbus::Result<Self> {
        Ok(self)
    }
}

impl<'a> Step for proxy::Builder<'a, zbus::Proxy<'a>> {
    type Made = Self;

    fn step(self) -> zbus::Result<Self> {
        Ok(self)
    }
}

impl Step for message::Builder<'_> {
    type Made = Self;

    fn step(self) -> zbus::Result<Self> {
        Ok(self)
    }
}

/// A connection to a bus.
pub(super) struct Connection(zbus::Connection);

impl Connection {
    /// The session bus of the user.
    pub(super) fn session() -> zbus::Result<Self> {
        block_on(zbus::Connection::session()).map(Self)
    }

    /// The bus at `address`.
    pub(super) fn at(address: &str) -> zbus::Result<Self> {
        let builder = zbus::connection::Builder::address(address).step()?;
        block_on(builder.build()).map(Self)
    }

    /// The object of the program `destination` at `path`, by one of its interfaces. It keeps no
    /// property, so each is asked for anew.
    pub(super) fn object<'p, P>(
        &self,
        destination: &'static str,
        path: P,
        interface: &'static str,
    ) -> zbus::Result<Object<'p>>
    where
        P: TryInto<ObjectPath<'p>>,
        P::Error: Into<zbus::Error>,
    {
        let builder = proxy::Builder::new(&self.0)
            .destination(destination)
            .step()?
            .path(path)
            .step()?
            .interface(interface)
            .step()?
            .cache_properties(CacheProperties::No);
        block_on(builder.build()).map(|proxy| Object(Some(proxy)))
    }
}

/// An object on the bus, by one of its interfaces, or none once it is dropped: what it holds of the
/// bus is let go on the runtime.
pub(super) struct Object<'p>(Option<zbus::Proxy<'p>>);

impl Drop for Object<'_> {
    fn drop(&mut self) {
        block_on(async { drop(self.0.take()) });
    }
}

impl Object<'_> {
    fn proxy(&self) -> &zbus::Proxy<'_> {
        self.0.as_ref().expect("it is there until the drop")
    }

    pub(super) fn path(&self) -> ObjectPath<'_> {
        self.proxy().path().as_ref()
    }

    /// Calls `method`, and reads the body of its answer.
    pub(super) fn call<B, R>(&self, method: &'static str, body: &B) -> zbus::Result<R>
    where
        B: Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d>,
    {
        block_on(self.proxy().call(method, body))
    }

    /// Calls `method`, and leaves the body of its answer unread.
    pub(super) fn call_method<B>(&self, method: &'static str, body: &B) -> zbus::Result<Message>
    where
        B: Serialize + DynamicType,
    {
        block_on(self.proxy().call_method(method, body))
    }

    /// The property `name`, which says yes or no.
    pub(super) fn is(&self, name: &str) -> zbus::Result<bool> {
        block_on(self.proxy().get_property(name))
    }

    /// The signals `name` that the object sends from now on.
    pub(super) fn receive_signal(&self, name: &'static str) -> zbus::Result<Signals> {
        block_on(self.proxy().receive_signal(name)).map(|signals| Signals(Some(signals)))
    }
}

/// The signals of one name of an object, in their order, or none once they are dropped: the bus is
/// told that they are asked for no more.
pub(super) struct Signals(Option<SignalStream<'static>>);

impl Drop for Signals {
    fn drop(&mut self) {
        if let Some(signals) = self.0.take() {
            block_on(signals.async_drop());
        }
    }
}

impl Signals {
    /// The next one, waited for, or none once the connection is closed.
    pub(super) fn next(&mut self) -> Option<Message> {
        let signals = self.0.as_mut()?;
        block_on(std::future::poll_fn(|cx| {
            Pin::new(&mut *signals).poll_next(cx)
        }))
    }
}
