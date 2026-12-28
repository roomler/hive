//! The calls of the bus that the store makes, each of which blocks its thread until the answer
//! came. `zbus` has asynchronous calls alone, and [`zbus::block_on`] runs each of them on a runtime
//! that it keeps for the process, whose own threads read the bus between two calls.
//!
//! The bound of a call holds the wait for its answer, and not the sending: a bus that is stopped
//! takes some hundred calls of one connection before the next waits.
//!
//! What stands here builds with the versions 5 and 6 of `zbus`: the names that version 6 gave anew
//! ([`Value`] and those beside it) and the steps of a builder ([`Step`]) are all in which they differ.

use std::future::poll_fn;
use std::pin::Pin;
use std::sync::mpsc;
use std::task::Poll;
use std::time::Duration;
use std::{io, thread};

use serde::Serialize;
use zbus::connection::Builder;
use zbus::export::futures_core::Stream;
use zbus::message::Message;
use zbus::proxy::CacheProperties;
#[allow(deprecated, reason = "version 6 has it under another name as well")]
use zbus::zvariant::{self, DynamicDeserialize, DynamicType};
use zbus::{AsyncDrop as _, MessageStream, block_on, message, proxy};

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

impl Step for Builder<'_> {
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
    /// The session bus that the environment names. A call that is not answered within `bound` ends,
    /// and so does the connecting.
    pub(super) fn session(bound: Duration) -> zbus::Result<Self> {
        Self::made(Builder::session().step()?, bound)
    }

    /// The bus at `address`, with the same bound.
    pub(super) fn at(address: &str, bound: Duration) -> zbus::Result<Self> {
        Self::made(Builder::address(address).step()?, bound)
    }

    /// `zbus` bounds each call by itself, but not the handshake before the first. So a thread
    /// connects, and is left to itself where the bus says nothing.
    fn made(builder: Builder<'static>, bound: Duration) -> zbus::Result<Self> {
        let builder = builder.method_timeout(bound);
        let (connected, answer) = mpsc::channel();
        thread::Builder::new()
            .name("hive-vault-bus".to_owned())
            .spawn(move || connected.send(block_on(builder.build())))?;
        answer
            .recv_timeout(bound)
            .unwrap_or_else(|_| Err(io::Error::from(io::ErrorKind::TimedOut).into()))
            .map(Self)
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

impl Connection {
    /// Calls `method` of the object of the program `destination` at `path`, whose answer can be waited
    /// for again once a bound has passed. A thread sends the call and waits, for as long as the
    /// program is on the bus and says nothing.
    pub(super) fn begin<B>(
        &self,
        destination: &'static str,
        path: &OwnedObjectPath,
        interface: &'static str,
        method: &'static str,
        body: &B,
    ) -> zbus::Result<Answer>
    where
        B: Serialize + DynamicType,
    {
        let call = Message::method_call(path.as_str(), method)
            .step()?
            .destination(destination)
            .step()?
            .interface(interface)
            .step()?
            .build(body)?;
        let object = self.object(destination, path.as_str().to_owned(), interface)?;
        let (answered, answer) = mpsc::channel();
        thread::Builder::new()
            .name("hive-vault-call".to_owned())
            .spawn(move || answered.send(object.answer_to(call)))?;
        Ok(Answer(answer))
    }
}

/// The answer to a call that was begun ([`Connection::begin`]).
pub(super) struct Answer(mpsc::Receiver<zbus::Result<Message>>);

impl Answer {
    /// The answer, where it comes within `bound`. It is given once.
    pub(super) fn within(&self, bound: Duration) -> Option<zbus::Result<Message>> {
        match self.0.recv_timeout(bound) {
            Ok(answer) => Some(answer),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => Some(Err(gone())),
        }
    }
}

/// What a call is answered with whose program left the bus, or whose connection closed.
fn gone() -> zbus::Error {
    io::Error::from(io::ErrorKind::BrokenPipe).into()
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

    /// Sends `call`, and waits for its answer without a bound. The message is dropped once it is
    /// sent, so that the value of a write is not held for as long as a service says nothing.
    fn answer_to(&self, call: Message) -> zbus::Result<Message> {
        let proxy = self.proxy();
        block_on(async {
            let mut owners = proxy.receive_owner_changed().await?;
            let mut messages = MessageStream::from(proxy.connection());
            let serial = Some(call.primary_header().serial_num());
            proxy.connection().send(&call).await?;
            drop(call);
            poll_fn(|cx| {
                loop {
                    match Pin::new(&mut messages).poll_next(cx) {
                        Poll::Ready(Some(Ok(message))) => {
                            if message.header().reply_serial() != serial {
                                continue;
                            }
                            return Poll::Ready(match message.message_type() {
                                message::Type::Error => Err(message.into()),
                                _ => Ok(message),
                            });
                        }
                        Poll::Ready(Some(Err(error))) => return Poll::Ready(Err(error)),
                        Poll::Ready(None) => return Poll::Ready(Err(gone())),
                        Poll::Pending => {
                            return Pin::new(&mut owners).poll_next(cx).map(|_| Err(gone()));
                        }
                    }
                }
            })
            .await
        })
    }

    /// Calls `method`, which asks the person, and gives the signal `name` that says what came of it,
    /// or none once the service has left its name on the bus. An error that answers the call ends the
    /// wait as well. The person has all the time there is: a service can answer the call at once or
    /// only after the person, so it is sent past the bound that `zbus` gives to the calls.
    pub(super) fn ask<B>(
        &self,
        method: &'static str,
        body: &B,
        name: &'static str,
    ) -> zbus::Result<Option<Message>>
    where
        B: Serialize + DynamicType,
    {
        let proxy = self.proxy();
        block_on(async {
            let mut owners = proxy.receive_owner_changed().await?;
            let mut signals = proxy.receive_signal(name).await?;
            let mut messages = MessageStream::from(proxy.connection());
            let call = Message::method_call(proxy.path(), method)
                .step()?
                .destination(proxy.destination())
                .step()?
                .interface(proxy.interface())
                .step()?
                .build(body)?;
            let serial = Some(call.primary_header().serial_num());
            proxy.connection().send(&call).await?;
            let came = poll_fn(|cx| {
                let ended = loop {
                    match Pin::new(&mut messages).poll_next(cx) {
                        Poll::Ready(Some(Ok(message))) => {
                            if message.message_type() == message::Type::Error
                                && message.header().reply_serial() == serial
                            {
                                break Poll::Ready(Err(message.into()));
                            }
                        }
                        Poll::Ready(Some(Err(error))) => break Poll::Ready(Err(error)),
                        Poll::Ready(None) => break Poll::Ready(Ok(None)),
                        Poll::Pending => {
                            break Pin::new(&mut owners).poll_next(cx).map(|_| Ok(None));
                        }
                    }
                };
                // A signal that came before the end is there by now, and it is what counts.
                match Pin::new(&mut signals).poll_next(cx) {
                    Poll::Ready(signal) => Poll::Ready(Ok(signal)),
                    Poll::Pending => ended,
                }
            })
            .await;
            signals.async_drop().await;
            came
        })
    }
}
