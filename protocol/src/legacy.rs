//! Device support for the older (legacy) diagnostic protocol.
//!
//! Use the [`connect`] function to automatically select the correct device
//! implementation based on the devices's software ID.

use crate::{
    Port,
    device::{
        self, Device, Error, id218, id324, id360, id419, id469, id517, id605, id629, id2088, id2895,
    },
    legacy::diagnostic::{BaudRate, Interface},
};
use alloc::boxed::Box;

pub mod diagnostic;

/// Result type for [`LegacyDevice`] operations.
pub type Result<T, E> = device::Result<T, diagnostic::Error<E>>;

/// A device that uses the legacy diagnostic interface.
///
/// Extends [`Device`] with access to the maximum baud rate and the underlying interface.
pub trait LegacyDevice: Device {
    /// Serial port used by the interface.
    type Port: Port;

    /// Returns the maximum supported baud rate for the interface.
    fn max_baud_rate(&self) -> BaudRate;

    /// Consumes the device and returns its interface.
    fn into_interface(self: Box<Self>) -> Interface<Self::Port>;
}

/// Connects to a legacy device, based on the detected software ID.
///
/// Returns a boxed [`LegacyDevice`] implementation on success.
///
/// # Errors
///
/// - [`Error::UnknownSoftwareId`] if the device's software ID is not recognized
///   by any supported implementation.
/// - [`Error::Protocol`] for any other errors during diagnostic communication.
///
/// # Examples
///
/// ```no_run
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let mut port = freemdu::serial::open("/dev/ttyACM0")?;
/// let mut dev = freemdu::legacy::connect(&mut port).await?;
///
/// println!("{}, software ID {}", dev.kind(), dev.software_id());
/// # Ok(())
/// # }
/// ```
pub async fn connect<'a, P: 'a + Port>(
    port: P,
) -> Result<Box<dyn LegacyDevice<Port = P, Error = diagnostic::Error<P::Error>> + 'a>, P::Error> {
    let mut intf = Interface::new(port).await?;
    let id = intf.query_software_id().await?;

    match id {
        id218::compatible_software_ids!() => {
            Ok(Box::new(id218::WashingMachine::initialize(intf, id).await?) as _)
        }
        id324::compatible_software_ids!() => {
            Ok(Box::new(id324::WashingMachine::initialize(intf, id).await?) as _)
        }
        id360::compatible_software_ids!() => {
            Ok(Box::new(id360::WashingMachine::initialize(intf, id).await?) as _)
        }
        id419::compatible_software_ids!() => {
            Ok(Box::new(id419::WashingMachine::initialize(intf, id).await?) as _)
        }
        id469::compatible_software_ids!() => {
            Ok(Box::new(id469::WashingMachine::initialize(intf, id).await?) as _)
        }
        id517::compatible_software_ids!() => {
            Ok(Box::new(id517::Glasswasher::initialize(intf, id).await?) as _)
        }
        id605::compatible_software_ids!() => {
            Ok(Box::new(id605::Dishwasher::initialize(intf, id).await?) as _)
        }
        id629::compatible_software_ids!() => {
            Ok(Box::new(id629::WashingMachine::initialize(intf, id).await?) as _)
        }
        id2088::compatible_software_ids!() => {
            Ok(Box::new(id2088::WashingMachine::initialize(intf, id).await?) as _)
        }
        id2895::compatible_software_ids!() => {
            Ok(Box::new(id2895::WashingMachine::initialize(intf, id).await?) as _)
        }
        _ => Err(Error::UnknownSoftwareId(id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device::DeviceKind,
        tests::{MockPort, init_logger},
    };
    use core::convert::Infallible;

    #[tokio::test]
    async fn connect_to_device() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x75, 0x02, 0x77, 0x00, 0x00, 0x00, 0x00]);

        {
            let dev = connect(&mut port).await?;

            assert_eq!(dev.software_id(), 629, "software ID should be correct");
            assert_eq!(
                dev.kind(),
                DeviceKind::WashingMachine,
                "device kind should be correct"
            );
        }

        assert_eq!(
            port.write_buf,
            [
                0x11, 0x00, 0x00, 0x02, 0x13, 0x00, 0x20, 0xea, 0x43, 0x00, 0x4d, 0x32, 0x02, 0x1f,
                0x00, 0x53, 0x40, 0xc2, 0x02, 0x01, 0x05, 0x01, 0x01,
            ],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn error_unknown_software_id() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0xff, 0xff, 0xfe, 0x00, 0x00]);
        let res = connect(&mut port).await;

        assert!(
            matches!(res, Err(Error::UnknownSoftwareId(0xffff))),
            "result should be unknown software ID error"
        );

        Ok(())
    }
}
