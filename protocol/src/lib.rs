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
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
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
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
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
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! # let mut port = freemdu::serial::open("/dev/ttyACM0")?;
//! let mut intf = freemdu::legacy::diagnostic::Interface::new(&mut port);
//! let id = intf.query_software_id().await?;
//! let mut machine = WashingMachine::initialize(intf, id).await?;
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
//! # async fn example() -> Result<(), Box<dyn std::error::Error>> {
//! # let mut port = freemdu::serial::open("/dev/ttyACM0")?;
//! let mut intf = freemdu::legacy::diagnostic::Interface::new(&mut port);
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

use core::error::Error;

/// Serial port parity bit mode.
#[derive(PartialEq, Eq, Copy, Clone, Debug)]
pub enum PortParity {
    /// No parity bit.
    None,
    /// Even parity.
    Even,
    /// Odd parity.
    Odd,
}

/// An asynchronous serial port abstraction.
///
/// This trait represents a byte-stream serial interface with explicit
/// configuration and asynchronous read/write semantics.
pub trait Port {
    /// Error type returned by all operations.
    type Error: Error;

    /// Sets the baud rate and parity bit mode of the port.
    async fn configure(&mut self, baud_rate: u32, parity: PortParity) -> Result<(), Self::Error>;

    /// Reads an exact number of bytes from the port.
    ///
    /// **Implementations MUST enforce a reasonable timeout on this operation.**
    async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), Self::Error>;

    /// Writes all bytes to the port.
    ///
    /// **Implementations MUST enforce a reasonable timeout on this operation.**
    async fn write_all(&mut self, buf: &[u8]) -> Result<(), Self::Error>;
}

impl<P: Port + ?Sized> Port for &mut P {
    type Error = P::Error;

    async fn configure(&mut self, baud_rate: u32, parity: PortParity) -> Result<(), Self::Error> {
        P::configure(self, baud_rate, parity).await
    }

    async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), Self::Error> {
        P::read_exact(self, buf).await
    }

    async fn write_all(&mut self, buf: &[u8]) -> Result<(), Self::Error> {
        P::write_all(self, buf).await
    }
}

/// Native asynchronous serial port implementation.
///
/// Uses the [`serial2-tokio`](https://crates.io/crates/serial2-tokio) crate.
#[cfg(feature = "native-serial")]
#[cfg_attr(docsrs, doc(cfg(feature = "native-serial")))]
pub mod serial {
    extern crate std;

    use crate::{Port, PortParity};
    use core::future;
    use log::trace;
    use serial2_tokio::{Parity, SerialPort, Settings};
    use std::{
        io::{Error, ErrorKind, Result},
        time::Duration,
    };
    use tokio::time;

    /// Timeout for read and write operations.
    const TIMEOUT: Duration = Duration::from_secs(1);

    /// Native serial port type implementing the [`Port`] trait.
    pub type NativePort = SerialPort;

    impl Port for SerialPort {
        type Error = Error;

        async fn configure(&mut self, baud_rate: u32, parity: PortParity) -> Result<()> {
            trace!("Configuring port with baud rate {baud_rate} and parity '{parity:?}'");

            let mut settings = self.get_configuration()?;

            settings.set_baud_rate(baud_rate)?;
            settings.set_parity(match parity {
                PortParity::None => Parity::None,
                PortParity::Even => Parity::Even,
                PortParity::Odd => Parity::Odd,
            });

            future::ready(self.set_configuration(&settings)).await
        }

        async fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
            time::timeout(TIMEOUT, async {
                let mut pos = 0;

                while pos < buf.len() {
                    match self.read(&mut buf[pos..]).await {
                        Ok(0) => break,
                        Ok(n) => pos += n,
                        Err(err) => return Err(err),
                    }
                }

                if pos == buf.len() {
                    Ok(())
                } else {
                    Err(Error::from(ErrorKind::UnexpectedEof))
                }
            })
            .await
            .map_err(|_| Error::from(ErrorKind::TimedOut))??;

            trace!("Read from port: {buf:02x?}");

            Ok(())
        }

        async fn write_all(&mut self, buf: &[u8]) -> Result<()> {
            trace!("Writing to port: {buf:02x?}");

            time::timeout(TIMEOUT, async {
                let mut n = 0;

                while n < buf.len() {
                    n += self.write(&buf[n..]).await?;
                }

                Ok(())
            })
            .await
            .map_err(|_| Error::from(ErrorKind::TimedOut))?
        }
    }

    /// Opens a native serial port at the given path.
    pub fn open(path: &str) -> Result<NativePort> {
        let port = SerialPort::open(path, |mut settings: Settings| {
            settings.set_raw();
            settings.set_baud_rate(2400)?;
            settings.set_parity(Parity::Even);

            Ok(settings)
        })?;

        port.discard_buffers()?;

        Ok(port)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Port, PortParity};
    use alloc::vec::Vec;
    use core::convert::Infallible;
    use log::{LevelFilter, trace};

    #[derive(Debug)]
    pub struct MockPort {
        pub baud_rate: u32,
        pub parity: PortParity,
        pub write_buf: Vec<u8>,
        read_buf: &'static [u8],
    }

    impl MockPort {
        pub fn new(read_buf: &'static [u8]) -> Self {
            Self {
                baud_rate: 0,
                parity: PortParity::None,
                write_buf: Vec::new(),
                read_buf,
            }
        }
    }

    impl Port for MockPort {
        type Error = Infallible;

        async fn configure(
            &mut self,
            baud_rate: u32,
            parity: PortParity,
        ) -> Result<(), Self::Error> {
            trace!("Configuring port with baud rate {baud_rate} and parity '{parity:?}'");
            self.baud_rate = baud_rate;
            self.parity = parity;

            Ok(())
        }

        async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), Self::Error> {
            let (head, tail) = self.read_buf.split_at(buf.len());

            buf.copy_from_slice(head);
            self.read_buf = tail;
            trace!("Read from port: {buf:02x?}");

            Ok(())
        }

        async fn write_all(&mut self, buf: &[u8]) -> Result<(), Self::Error> {
            trace!("Writing to port: {buf:02x?}");
            self.write_buf.extend_from_slice(buf);

            Ok(())
        }
    }

    pub fn init_logger() {
        let _ = env_logger::builder()
            .filter_level(LevelFilter::max())
            .is_test(true)
            .try_init();
    }
}
