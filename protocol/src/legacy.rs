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
use log::debug;
use strum::IntoEnumIterator;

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
/// The connection is initially established at 2400 baud.
/// If the device supports a higher baud rate
/// and the specified maximum baud rate permits it,
/// the connection is automatically upgraded.
///
/// Returns a boxed [`LegacyDevice`] implementation on success.
///
/// # Errors
///
/// - [`Error::InvalidArgument`] if the specified maximum baud rate
///   is below the lowest valid value.
/// - [`Error::UnknownSoftwareId`] if the device's software ID is not recognized
///   by any supported implementation.
/// - [`Error::Protocol`] for any other errors during diagnostic communication.
///
/// # Examples
///
/// ```no_run
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let mut port = freemdu::serial::open("/dev/ttyACM0")?;
/// let mut dev = freemdu::legacy::connect(&mut port, 2400).await?;
///
/// println!("{}, software ID {}", dev.kind(), dev.software_id());
/// # Ok(())
/// # }
/// ```
pub async fn connect<'a, P: Port + 'a>(
    port: P,
    max_baud_rate: u32,
) -> Result<Box<dyn LegacyDevice<Port = P, Error = diagnostic::Error<P::Error>> + 'a>, P::Error> {
    // Reject if no baud rate variant is at or below the specified limit
    let rate_limit = BaudRate::iter()
        .rfind(|r| r.as_baud() <= max_baud_rate)
        .ok_or(Error::InvalidArgument)?;

    let intf = Interface::new(port).await?;
    let dev = connect_device(intf).await?;
    let rate = dev.max_baud_rate().min(rate_limit);

    // Avoid setting the device's baud rate to 9600.
    // This specific rate is retained across disconnects,
    // so reconnecting requires starting at 9600 again.
    // Higher baud rates fall back to 2400 after a timeout,
    // which keeps the connection logic simple.
    if rate <= BaudRate::Baud9600 {
        return Ok(dev);
    }

    debug!("Upgrading connection to {} baud", rate.as_baud());

    let mut intf = dev.into_interface();

    intf.set_baud_rate(rate).await?;

    connect_device(intf).await
}

async fn connect_device<'a, P: Port + 'a>(
    mut intf: Interface<P>,
) -> Result<Box<dyn LegacyDevice<Port = P, Error = diagnostic::Error<P::Error>> + 'a>, P::Error> {
    let id = intf.query_software_id().await?;

    debug!("Found device with software ID {id}");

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
    use crate::tests::{MockPort, init_logger};
    use core::convert::Infallible;

    #[tokio::test]
    async fn connect_2400_baud() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x75, 0x02, 0x77, 0x00, 0x00, 0x00, 0x00]);

        connect(&mut port, 9600).await?;

        // Baud rate of 9600 must be avoided
        assert_eq!(
            port.baud_rate,
            BaudRate::Baud2400.as_baud(),
            "port baud rate should be correct"
        );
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
    async fn error_invalid_argument() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[]);
        let res = connect(&mut port, 1200).await;

        assert!(
            matches!(res, Err(Error::InvalidArgument)),
            "result should be invalid argument error"
        );

        Ok(())
    }

    #[tokio::test]
    async fn error_unknown_software_id() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0xff, 0xff, 0xfe, 0x00, 0x00]);
        let res = connect(&mut port, 2400).await;

        assert!(
            matches!(res, Err(Error::UnknownSoftwareId(0xffff))),
            "result should be unknown software ID error"
        );

        Ok(())
    }
}
