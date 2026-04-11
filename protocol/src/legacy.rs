//! Device support for the older (legacy) diagnostic protocol.
//!
//! Use the [`connect`] function to automatically select the correct device
//! implementation based on the devices's software ID.

use crate::{
    device::{
        Device, Error, Result, id218, id324, id360, id419, id469, id517, id605, id629, id2088,
        id2895,
    },
    legacy::diagnostic::Interface,
};
use alloc::boxed::Box;
use embedded_io_async::{Read, Write};

pub mod diagnostic;

/// Connects to a device asynchronously, based on the detected software ID.
///
/// Returns a boxed [`Device`] implementation on success.
///
/// # Errors
///
/// - [`Error::UnknownSoftwareId`] if the device's software ID is not recognized
///   by any supported implementation.
/// - [`Error::LegacyProtocol`] for any other errors during diagnostic communication.
///
/// # Examples
///
/// ```no_run
/// # async fn example() -> freemdu::device::Result<(), freemdu::serial::PortError> {
/// let mut port = freemdu::serial::open("/dev/ttyACM0")?;
/// let mut dev = freemdu::legacy::connect(&mut port).await?;
///
/// println!("{}, software ID {}", dev.kind(), dev.software_id());
/// # Ok(())
/// # }
/// ```
pub async fn connect<'a, P: 'a + Read + Write>(
    port: P,
) -> Result<Box<dyn Device<P, Error = P::Error> + 'a>, P::Error> {
    let mut intf = Interface::new(port);
    let id = intf.query_software_id().await?;

    match id {
        id218::compatible_software_ids!() => {
            Ok(Box::new(id218::WashingMachine::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id324::compatible_software_ids!() => {
            Ok(Box::new(id324::WashingMachine::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id360::compatible_software_ids!() => {
            Ok(Box::new(id360::WashingMachine::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id419::compatible_software_ids!() => {
            Ok(Box::new(id419::WashingMachine::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id469::compatible_software_ids!() => {
            Ok(Box::new(id469::WashingMachine::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id517::compatible_software_ids!() => {
            Ok(Box::new(id517::Glasswasher::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id605::compatible_software_ids!() => {
            Ok(Box::new(id605::Dishwasher::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id629::compatible_software_ids!() => {
            Ok(Box::new(id629::WashingMachine::initialize(intf, id).await?)
                as Box<dyn Device<P, Error = P::Error>>)
        }
        id2088::compatible_software_ids!() => Ok(Box::new(
            id2088::WashingMachine::initialize(intf, id).await?,
        ) as Box<dyn Device<P, Error = P::Error>>),
        id2895::compatible_software_ids!() => Ok(Box::new(
            id2895::WashingMachine::initialize(intf, id).await?,
        ) as Box<dyn Device<P, Error = P::Error>>),
        _ => Err(Error::UnknownSoftwareId(id)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::DeviceKind;
    use alloc::collections::vec_deque::VecDeque;
    use core::convert::Infallible;
    use log::LevelFilter;

    fn init_logger() {
        let _ = env_logger::builder()
            .filter_level(LevelFilter::max())
            .is_test(true)
            .try_init();
    }

    #[tokio::test]
    async fn connect_to_device() -> Result<(), Infallible> {
        init_logger();

        let mut deque = VecDeque::from([0x00, 0x75, 0x02, 0x77, 0x00, 0x00, 0x00, 0x00]);

        {
            let dev = connect(&mut deque).await?;

            assert_eq!(dev.software_id(), 629, "software ID should be correct");
            assert_eq!(
                dev.kind(),
                DeviceKind::WashingMachine,
                "device kind should be correct"
            );
        }

        assert_eq!(
            deque,
            [
                0x11, 0x00, 0x00, 0x02, 0x13, 0x00, 0x20, 0xea, 0x43, 0x00, 0x4d, 0x32, 0x02, 0x1f,
                0x00, 0x53, 0x40, 0xc2, 0x02, 0x01, 0x05, 0x01, 0x01,
            ],
            "deque contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn error_unknown_software_id() -> Result<(), Infallible> {
        init_logger();

        let mut deque = VecDeque::from([0x00, 0xff, 0xff, 0xfe, 0x00, 0x00]);
        let res = connect(&mut deque).await;

        assert!(
            matches!(res, Err(Error::UnknownSoftwareId(0xffff))),
            "result should be unknown software ID error"
        );

        Ok(())
    }
}
