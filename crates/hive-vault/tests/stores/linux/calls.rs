//! The calls that the tests make to a bus, each of which waits for its answer. They build with the
//! versions 5 and 6 of `zbus`, as the calls of the store do.

#[allow(deprecated, reason = "version 6 has it under another name as well")]
use zbus::zvariant::{self, DynamicDeserialize, DynamicType};
use zbus::{Connection, block_on};

#[allow(deprecated, reason = "version 6 has it under another name as well")]
pub type Value<'a> = zvariant::Value<'a>;
#[allow(deprecated, reason = "version 6 has it under another name as well")]
pub type OwnedValue = zvariant::OwnedValue;
#[allow(deprecated, reason = "version 6 has it under another name as well")]
pub type OwnedObjectPath = zvariant::OwnedObjectPath;

/// A step of a builder of `zbus`, or a value that one of its versions has at once. Version 5 gives a
/// `Result` at each step, and version 6 the builder, which says at its end what is wrong.
pub trait Step {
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

/// A connection to the bus at `address`.
pub fn connect(address: &str) -> Connection {
    let builder = zbus::connection::Builder::address(address).step().unwrap();
    block_on(builder.build()).unwrap()
}

/// An object of the secret service on a bus, by one of its interfaces.
pub struct Object(zbus::Proxy<'static>);

impl Object {
    pub fn new(bus: &Connection, path: &str, interface: &str) -> Self {
        let made = zbus::Proxy::new(
            bus,
            "org.freedesktop.secrets",
            path.to_owned(),
            interface.to_owned(),
        );
        Self(block_on(made).unwrap())
    }

    pub fn call<B, R>(&self, method: &'static str, body: &B) -> zbus::Result<R>
    where
        B: serde::Serialize + DynamicType,
        R: for<'d> DynamicDeserialize<'d>,
    {
        block_on(self.0.call(method, body))
    }

    /// The property `name`, which says yes or no.
    pub fn is(&self, name: &str) -> zbus::Result<bool> {
        block_on(self.0.get_property(name))
    }
}
