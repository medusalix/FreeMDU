//! Communicate with Miele appliances via their proprietary diagnostic interface.
//!
//! # Overview
//!
//! The `freemdu` crate implements the proprietary Miele diagnostic protocol.
//! It offers an asynchronous, platform-agnostic API for communicating
//! with Miele appliances via the diagnostic interface.
//!
//! Depending on your needs, you can:
//!
//! - Use the high-level [`device`] module to query diagnostic properties and trigger actions.
//! - Instantiate device implementations (e.g. [`device::id629`]) to access model-specific methods.
//! - Work directly with the low-level diagnostic [`Interface`](crate::legacy::diagnostic::Interface).
//!
//! # Getting started
//!
//! Most Miele appliances expose a diagnostic UART on their control board.
//! To communicate with it, you need a UART interface configured as follows:
//!
//! - **Baud rate:** 2400
//! - **Parity:** Even
//! - **Data bits:** 8
//! - **Stop bits:** 1
//!
//! If you enable the `native-serial` feature, you can obtain a compatible
//! serial port instance using [`serial::open`]:
//!
//! ```no_run
//! # #[tokio::main]
//! # async fn main() -> freemdu::device::Result<(), freemdu::serial::PortError> {
//! let mut port = freemdu::serial::open("/dev/ttyACM0")?;
//! # Ok(())
//! # }
//! ```
//!
//! The UART connection can be provided by a USB–UART adapter.
//! In that case, the adapter's RX, TX and GND lines must be connected to
//! the corresponding pins on the appliance's control board.
//!
//! <div class="warning">
//! Because the control board is typically not galvanically isolated,
//! working on it may expose you to dangerous voltages.
//! Always take appropriate safety precautions!
//! </div>
//!
//! Alternatively, you can access the interface through a compatible
//! **optical communication adapter**.
//! Instructions for building a simple adapter are available on the
//! [FreeMDU project page](https://github.com/medusalix/FreeMDU).
//!
//! # Examples
//!
//! The following examples demonstrate the primary ways to communicate with devices:
//!
//! ## Querying device properties using the high-level [`device`] module
//!
//! The recommended way to connect to a device is via [`legacy::connect`],
//! which identifies the device and provides access to its properties and actions:
//!
//! ```no_run
//! # #[tokio::main]
//! # async fn main() -> freemdu::device::Result<(), freemdu::serial::PortError> {
//! # let mut port = freemdu::serial::open("/dev/ttyACM0")?;
//! let mut dev = freemdu::legacy::connect(&mut port).await?;
//!
//! for prop in dev.properties() {
//!    let val = dev.query_property(prop).await?;
//!
//!    println!("{prop:?}: {val:?}");
//! }
//!
//! # Ok(())
//! # }
//! ```
//!
//! ## Working with a specific device implementation
//!
//! For model-specific access, a corresponding device instance has to be instantiated directly.
//! This provides additional methods beyond the general [`device::Device`] trait:
//!
//! ```no_run
//! use freemdu::device::{Device, id629::WashingMachine};
//!
//! # #[tokio::main]
//! # async fn main() -> freemdu::device::Result<(), freemdu::serial::PortError> {
//! # let mut port = freemdu::serial::open("/dev/ttyACM0")?;
//! let mut machine = WashingMachine::connect(&mut port).await?;
//!
//! println!("Program type: {}", machine.query_program_type().await?);
//! println!("Program options: {}", machine.query_program_options().await?);
//!
//! machine.start_program().await?;
//!
//! # Ok(())
//! # }
//! ```
//!
//! ## Low-level diagnostic access using [`Interface`](crate::legacy::diagnostic::Interface)
//!
//! Advanced users can interact with the raw diagnostic protocol through the
//! low-level [`Interface`](crate::legacy::diagnostic::Interface):
//!
//! ```no_run
//! # #[tokio::main]
//! # async fn main() -> freemdu::device::Result<(), freemdu::serial::PortError> {
//! # let mut port = freemdu::serial::open("/dev/ttyACM0")?;
//! let mut intf = freemdu::legacy::diagnostic::Interface::new(port);
//!
//! println!("Software ID: {}", intf.query_software_id().await?);
//!
//! intf.unlock_read_access(0x1234).await?;
//! intf.unlock_full_access(0x5678).await?;
//!
//! let mem: [u8; 16] = intf.read_memory(0x0000).await?;
//!
//! println!("Memory contents: {:x?}", mem);
//!
//! # Ok(())
//! # }
//! ```
//!
//! # Protocol details
//!
//! The diagnostic interface is protected by two **16-bit keys**.
//! Each appliance model or electronics board typically has
//! its own unique keys required to unlock the diagnostic interface.
//! The supported devices are listed on the
//! [FreeMDU project page](https://github.com/medusalix/FreeMDU).
//!
//! Once fully unlocked, the appliance accepts all diagnostic commands.
//! However, the interface automatically locks again after 3 seconds
//! of inactivity, so tools must send commands periodically to maintain access.

#![no_std]
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;

pub mod device;
pub mod legacy;

/// Native asynchronous serial port support for [`Interface`](legacy::diagnostic::Interface).
///
/// Uses the [`serial2-tokio`](https://crates.io/crates/serial2-tokio) crate.
#[cfg(feature = "native-serial")]
#[cfg_attr(docsrs, doc(cfg(feature = "native-serial")))]
pub mod serial {
    extern crate std;

    use crate::legacy::diagnostic::Error;
    use embedded_io_adapters::tokio_1::FromTokio;
    use embedded_io_async::ErrorType;
    use serial2_tokio::{Parity, SerialPort, Settings};

    /// Serial port type implementing [`Read`](embedded_io_async::Read)
    /// and [`Write`](embedded_io_async::Write).
    pub type Port = FromTokio<SerialPort>;

    /// Port-specific error type to be used as `E` for the generic [`Error<E>`] type.
    pub type PortError = <Port as ErrorType>::Error;

    /// Opens a native serial port at the given path.
    ///
    /// Returns a [`Port`] that can be passed to [`Interface::new`](crate::legacy::diagnostic::Interface::new).
    pub fn open(path: &str) -> Result<Port, Error<std::io::Error>> {
        let port = SerialPort::open(path, |mut settings: Settings| {
            settings.set_raw();
            settings.set_baud_rate(2400)?;
            settings.set_parity(Parity::Even);

            Ok(settings)
        })?;

        port.discard_buffers()?;

        Ok(FromTokio::new(port))
    }
}
