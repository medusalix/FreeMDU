//! Old (legacy) diagnostic protocol implementation.

use crate::{Port, PortParity};
use core::{
    fmt::{Debug, Display, Formatter},
    num::Wrapping,
};
use log::{trace, warn};
use strum::{EnumIter, FromRepr};

/// Result type for [`Interface`] operations.
///
/// Uses [`Error<E>`] as the error variant, which can include port-specific errors.
pub type Result<T, E> = core::result::Result<T, Error<E>>;

/// Error type for [`Interface`] operations.
///
/// The generic parameter `E` allows the error type to carry a port-specific error.
///
/// This enum is marked `#[non_exhaustive]` to allow for future variants.
#[non_exhaustive]
#[derive(PartialEq, Eq, Debug)]
pub enum Error<E> {
    /// The provided argument is invalid.
    InvalidArgument,
    /// Data received by or from the device has an incorrect checksum.
    IncorrectChecksum,
    /// The device received an invalid command.
    InvalidCommand,
    /// The device returned an invalid response.
    InvalidResponse,
    /// A port-specific input/output error.
    Io(E),
}

impl<E: core::error::Error> Display for Error<E> {
    fn fmt(&self, f: &mut Formatter) -> core::fmt::Result {
        match self {
            Self::InvalidArgument => write!(f, "invalid argument"),
            Self::IncorrectChecksum => write!(f, "incorrect checksum"),
            Self::InvalidCommand => write!(f, "invalid command"),
            Self::InvalidResponse => write!(f, "invalid response"),
            Self::Io(err) => write!(f, "input/output error: {err}"),
        }
    }
}

impl<E: core::error::Error> core::error::Error for Error<E> {}

impl<E> From<E> for Error<E> {
    fn from(err: E) -> Self {
        Self::Io(err)
    }
}

/// Baud rate used by the diagnostic interface.
#[derive(FromRepr, EnumIter, PartialEq, Eq, PartialOrd, Ord, Copy, Clone, Debug)]
#[repr(u8)]
pub enum BaudRate {
    /// 2400 baud.
    Baud2400,
    /// 9600 baud.
    Baud9600,
    /// 19200 baud.
    Baud19200,
    /// 38400 baud.
    Baud38400,
    /// 57600 baud.
    Baud57600,
    /// 76800 baud.
    Baud76800,
    /// 115200 baud.
    Baud115200,
}

impl BaudRate {
    /// Returns the numeric baud rate value.
    #[must_use]
    pub const fn as_baud(self) -> u32 {
        match self {
            Self::Baud2400 => 2400,
            Self::Baud9600 => 9600,
            Self::Baud19200 => 19200,
            Self::Baud38400 => 38400,
            Self::Baud57600 => 57600,
            Self::Baud76800 => 76800,
            Self::Baud115200 => 115_200,
        }
    }
}

/// Command code used by the diagnostic interface.
#[derive(Debug)]
#[repr(u8)]
enum Command {
    Lock = 0x10,
    QuerySoftwareId = 0x11,
    UnlockReadAccess = 0x20,
    UnlockSmartHomeAccess = 0x21, // Available on newer devices
    ReadMemory = 0x30,
    ReadEeprom = 0x31,
    UnlockFullAccess = 0x32,
    ExtendAddress = 0x37,    // Available on newer devices
    QueryMaxBaudRate = 0x38, // Available on newer devices
    WriteMemory = 0x40,
    WriteEeprom = 0x41,
    JumpToSubroutine = 0x42,
    Halt = 0x45,
    SetBaudRate2400 = 0x46,
    SetBaudRate9600 = 0x47,
    SetChunkSize = 0x4a,     // Available on newer devices
    SetBaudRate = 0x4b,      // Available on newer devices
    Reset = 0x4e,            // Available on newer devices
    RequestSmartHome = 0x85, // Available on newer devices
}

/// Request frame sent to the diagnostic interface.
#[derive(Debug)]
struct Request {
    cmd: Command,
    param: u16,
    len: u8,
}

impl Request {
    pub fn new(cmd: Command, param: u16, len: u8) -> Self {
        let req = Self { cmd, param, len };

        trace!("New request: {req:x?}");

        req
    }
}

impl From<Request> for Payload<4> {
    fn from(req: Request) -> Self {
        let mut buf = [0x00; 4];

        buf[0] = req.cmd as u8;
        buf[1..3].copy_from_slice(&req.param.to_le_bytes());
        buf[3] = req.len;

        Self(buf)
    }
}

/// Diagnostic interface response code.
///
/// Used in communication with the device, both when
/// sending requests and when interpreting responses.
#[derive(FromRepr, Debug)]
#[repr(u8)]
enum ResponseCode {
    Success,
    IncorrectChecksum,
    InvalidCommand,
}

/// Diagnostic interface payload.
///
/// Wraps a fixed-size byte array used for communication with the device.
/// When sent or received through an [`Interface`], the payload is automatically
/// split or reassembled into chunks.
///
/// Several [`From`] implementations are provided to convert between `Payload`
/// and common primitive types.
#[derive(Debug)]
pub struct Payload<const N: usize>([u8; N]);

impl<const N: usize> From<[u8; N]> for Payload<N> {
    fn from(data: [u8; N]) -> Self {
        Self(data)
    }
}

impl From<u8> for Payload<1> {
    fn from(val: u8) -> Self {
        Self(val.to_le_bytes())
    }
}

impl From<u16> for Payload<2> {
    fn from(val: u16) -> Self {
        Self(val.to_le_bytes())
    }
}

impl From<u32> for Payload<4> {
    fn from(val: u32) -> Self {
        Self(val.to_le_bytes())
    }
}

impl<const N: usize> From<Payload<N>> for [u8; N] {
    fn from(payload: Payload<N>) -> Self {
        payload.0
    }
}

impl From<Payload<1>> for u8 {
    fn from(payload: Payload<1>) -> Self {
        Self::from_le_bytes(payload.0)
    }
}

impl From<Payload<2>> for u16 {
    fn from(payload: Payload<2>) -> Self {
        Self::from_le_bytes(payload.0)
    }
}

impl From<Payload<4>> for u32 {
    fn from(payload: Payload<4>) -> Self {
        Self::from_le_bytes(payload.0)
    }
}

/// Diagnostic protocol interface.
///
/// Requires a port implementing the [`Port`] trait for communication.
///
/// Most users should access devices through the [`device`](crate::device) module:
///
/// - Use [`legacy::connect`](crate::legacy::connect) to obtain a [`device::Device`](crate::device::Device)
///   trait object with high-level methods for querying properties and triggering actions.
/// - Alternatively, use one of the [`device`](crate::device) submodules directly if you only need
///   support for a specific device.
///
/// [`Interface`] is only intended for advanced use cases where direct,
/// low-level access to the diagnostic protocol is required.
/// After 3 seconds of inactivity, the device resets its protocol state,
/// which may require constructing a new [`Interface`].
///
/// # Examples
///
/// ```no_run
/// # async fn example() -> Result<(), Box<dyn std::error::Error>> {
/// let mut port = freemdu::serial::open("/dev/ttyACM0")?;
/// let mut intf = freemdu::legacy::diagnostic::Interface::new(port).await?;
///
/// println!("Software ID: {}", intf.query_software_id().await?);
///
/// intf.unlock_read_access(0x1234).await?;
/// intf.unlock_full_access(0x5678).await?;
///
/// let mem: [u8; 16] = intf.read_memory(0x0000).await?;
///
/// println!("Memory: {mem:x?}");
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct Interface<P> {
    port: P,
    chunk_size: u8,
}

impl<P: Port> Interface<P> {
    /// Constructs a new diagnostic interface.
    ///
    /// Configures the serial port as required by the protocol.
    ///
    /// # Errors
    ///
    /// - [`Error::Io`] if configuring the serial port fails.
    pub async fn new(mut port: P) -> Result<Self, P::Error> {
        port.configure(BaudRate::Baud2400.as_baud(), PortParity::Even)
            .await?;

        Ok(Self {
            port,
            chunk_size: 4, // Default size, adjustable on newer devices
        })
    }

    /// Locks the diagnostic interface.
    ///
    /// This command resets the device's diagnostic access level.
    /// After locking, any further diagnostic operations require
    /// repeating the full unlock sequence.
    pub async fn lock(&mut self) -> Result<(), P::Error> {
        self.send(Request::new(Command::Lock, 0x0000, 0x00).into())
            .await
    }

    /// Queries the software ID of the device.
    ///
    /// This number identifies the software/firmware running on the device.
    /// Note that different electronics boards can share the same software ID.
    ///
    /// This must be called first as part of the unlock sequence.
    /// See [`Interface::unlock_read_access`] for the next step.
    pub async fn query_software_id(&mut self) -> Result<u16, P::Error> {
        self.send(Request::new(Command::QuerySoftwareId, 0x0000, 0x02).into())
            .await?;

        Ok(self.receive().await?.into())
    }

    /// Unlocks read-only diagnostic access.
    ///
    /// Before calling this function, the software ID must be
    /// queried using [`Interface::query_software_id`].
    /// Diagnostic access requires a key, which is typically unique for each software ID.
    ///
    /// Successfully unlocking read access enables the following functions:
    ///
    /// - [`Interface::read_memory`]
    /// - [`Interface::read_eeprom`]
    /// - [`Interface::query_max_baud_rate`]
    /// - [`Interface::send_smart_home_request`]
    pub async fn unlock_read_access(&mut self, key: u16) -> Result<(), P::Error> {
        self.send(Request::new(Command::UnlockReadAccess, key, 0x00).into())
            .await
    }

    /// Unlocks access to the smart home functionality.
    ///
    /// Smart home functionality is only supported on newer devices.
    ///
    /// Before calling this function, the software ID must be
    /// queried using [`Interface::query_software_id`].
    /// Unlike diagnostic access, unlocking smart home features does not
    /// require a device-specific key.
    ///
    /// Successfully unlocking smart home access enables the following functions:
    ///
    /// - [`Interface::query_max_baud_rate`]
    /// - [`Interface::set_baud_rate`]
    /// - [`Interface::set_chunk_size`]
    /// - [`Interface::send_smart_home_request`]
    pub async fn unlock_smart_home_access(&mut self) -> Result<(), P::Error> {
        self.send(Request::new(Command::UnlockSmartHomeAccess, 0x0000, 0x00).into())
            .await
    }

    /// Reads data from the device's memory.
    ///
    /// Newer devices support reading up to 65535 bytes from a 32-bit memory address,
    /// while older devices are limited to 255 bytes and 16-bit addresses.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidArgument`] if the payload length exceeds 65535 bytes.
    pub async fn read_memory<L: From<Payload<N>>, const N: usize>(
        &mut self,
        addr: u32,
    ) -> Result<L, P::Error> {
        let len: u16 = N.try_into().map_err(|_| Error::InvalidArgument)?;

        // Send upper bytes of address or length
        if addr > 0xffff || len > 0xff {
            self.send(
                Request::new(
                    Command::ExtendAddress,
                    (addr >> 16) as u16,
                    (len >> 8) as u8,
                )
                .into(),
            )
            .await?;
        }

        self.send(
            Request::new(
                Command::ReadMemory,
                (addr & 0xffff) as u16,
                (len & 0xff) as u8,
            )
            .into(),
        )
        .await?;

        Ok(self.receive().await?.into())
    }

    /// Reads data from the device's EEPROM.
    ///
    /// For older devices, the address must be specified in words, not bytes.
    /// As an example, to read a byte at address `0x64`, provide the word address `0x32`.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidArgument`] if the payload length exceeds 255 bytes.
    pub async fn read_eeprom<L: From<Payload<N>>, const N: usize>(
        &mut self,
        addr: u16,
    ) -> Result<L, P::Error> {
        let len = N.try_into().map_err(|_| Error::InvalidArgument)?;

        self.send(Request::new(Command::ReadEeprom, addr, len).into())
            .await?;

        Ok(self.receive().await?.into())
    }

    /// Queries the device's maximum supported baud rate.
    ///
    /// The maximum baud rate can only be queried on newer devices.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidResponse`] if the device responds with an invalid baud rate.
    pub async fn query_max_baud_rate(&mut self) -> Result<BaudRate, P::Error> {
        self.send(Request::new(Command::QueryMaxBaudRate, 0x0000, 0x02).into())
            .await?;

        let resp: [u8; 2] = self.receive().await?.into();

        BaudRate::from_repr(resp[1]).ok_or(Error::InvalidResponse)
    }

    /// Unlocks full diagnostic access.
    ///
    /// Before calling this function, read-only access has to be
    /// unlocked using [`Interface::unlock_read_access`].
    /// Diagnostic access requires a key, which is typically unique for each software ID.
    ///
    /// Successfully unlocking full access enables the following functions:
    ///
    /// - [`Interface::write_memory`]
    /// - [`Interface::write_eeprom`]
    /// - [`Interface::jump_to_subroutine`]
    /// - [`Interface::halt`]
    /// - [`Interface::set_baud_rate`]
    /// - [`Interface::set_chunk_size`]
    /// - [`Interface::reset`]
    pub async fn unlock_full_access(&mut self, key: u16) -> Result<(), P::Error> {
        self.send(Request::new(Command::UnlockFullAccess, key, 0x00).into())
            .await
    }

    /// Writes data to the device's memory.
    ///
    /// Newer devices support writing up to 65535 bytes to a 32-bit memory address,
    /// while older devices are limited to 255 bytes and 16-bit addresses.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidArgument`] if the payload length exceeds 65535 bytes.
    pub async fn write_memory<L: Into<Payload<N>>, const N: usize>(
        &mut self,
        addr: u32,
        payload: L,
    ) -> Result<(), P::Error> {
        let len: u16 = N.try_into().map_err(|_| Error::InvalidArgument)?;

        // Send upper bytes of address or length
        if addr > 0xffff || len > 0xff {
            self.send(
                Request::new(
                    Command::ExtendAddress,
                    (addr >> 16) as u16,
                    (len >> 8) as u8,
                )
                .into(),
            )
            .await?;
        }

        self.send(
            Request::new(
                Command::WriteMemory,
                (addr & 0xffff) as u16,
                (len & 0xff) as u8,
            )
            .into(),
        )
        .await?;
        self.send(payload.into()).await
    }

    /// Writes data to the device's EEPROM.
    ///
    /// For older devices, the address must be specified in words, not bytes.
    /// As an example, to write a byte at address `0x64`, provide the word address `0x32`.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidArgument`] if the payload length exceeds 255 bytes.
    pub async fn write_eeprom<L: Into<Payload<N>>, const N: usize>(
        &mut self,
        addr: u16,
        payload: L,
    ) -> Result<(), P::Error> {
        let len = N.try_into().map_err(|_| Error::InvalidArgument)?;

        self.send(Request::new(Command::WriteEeprom, addr, len).into())
            .await?;
        self.send(payload.into()).await
    }

    /// Jumps to a specified subroutine and waits for it to return.
    ///
    /// Newer devices support jumping to a 32-bit memory address,
    /// while older devices are limited to 16-bit addresses.
    ///
    /// This resets the device's diagnostic access level.
    /// The interface must be unlocked again after this operation
    /// to perform further diagnostic commands.
    pub async fn jump_to_subroutine(&mut self, addr: u32) -> Result<(), P::Error> {
        // Send upper bytes of address
        if addr > 0xffff {
            self.send(Request::new(Command::ExtendAddress, (addr >> 16) as u16, 0x00).into())
                .await?;
        }

        // Response is sent once subroutine returns
        self.send(Request::new(Command::JumpToSubroutine, (addr & 0xffff) as u16, 0x00).into())
            .await?;

        Ok(self.port.read_exact(&mut [0x00]).await?)
    }

    /// Halts the device's normal operation.
    ///
    /// Causes the device to enter an infinite loop.
    pub async fn halt(&mut self) -> Result<(), P::Error> {
        self.send(Request::new(Command::Halt, 0x0000, 0x00).into())
            .await
    }

    /// Sets the device's baud rate.
    ///
    /// Baud rates above 9600 baud are only supported on newer devices.
    /// On these devices, the maximum supported baud rate
    /// can be queried via [`Interface::query_max_baud_rate`].
    /// If a higher-than-supported baud rate is requested on a newer device,
    /// it will automatically fall back to the highest supported baud rate.
    ///
    /// This resets the device's diagnostic access level.
    /// The interface must be unlocked again after this operation
    /// to perform further diagnostic commands.
    pub async fn set_baud_rate(&mut self, rate: BaudRate) -> Result<(), P::Error> {
        let rate = match rate {
            BaudRate::Baud2400 => {
                self.send(Request::new(Command::SetBaudRate2400, 0x0000, 0x00).into())
                    .await?;

                rate
            }
            BaudRate::Baud9600 => {
                self.send(Request::new(Command::SetBaudRate9600, 0x0000, 0x00).into())
                    .await?;

                rate
            }
            _ => {
                self.send(Request::new(Command::SetBaudRate, rate as u16, 0x01).into())
                    .await?;

                // Device responds with actual baud rate
                let new_rate: u8 = self.receive().await?.into();
                let new_rate = BaudRate::from_repr(new_rate).ok_or(Error::InvalidResponse)?;

                if new_rate != rate {
                    warn!(
                        "Baud rate {} was rejected, using {} instead",
                        new_rate.as_baud(),
                        rate.as_baud()
                    );
                }

                new_rate
            }
        };

        Ok(self
            .port
            .configure(rate.as_baud(), PortParity::Even)
            .await?)
    }

    /// Configures the diagnostic frame chunk size.
    ///
    /// The chunk size can only be adjusted on newer devices.
    ///
    /// If the requested size is outside the supported range,
    /// it is clamped by the device to the nearest supported boundary.
    /// The supported range is device-specific,
    /// but is typically between 4 and 128 bytes.
    pub async fn set_chunk_size(&mut self, size: u8) -> Result<(), P::Error> {
        self.send(Request::new(Command::SetChunkSize, u16::from(size), 0x01).into())
            .await?;

        // Device responds with actual chunk size
        self.chunk_size = self.receive().await?.into();

        Ok(())
    }

    /// Resets the device's microcontroller.
    ///
    /// A reset can only be performed on newer devices.
    pub async fn reset(&mut self) -> Result<(), P::Error> {
        self.send(Request::new(Command::Reset, 0x0000, 0x00).into())
            .await
    }

    /// Sends a smart home request to the device and returns the response.
    ///
    /// Smart home functionality is only supported on newer devices.
    ///
    /// # Errors
    ///
    /// - [`Error::InvalidArgument`] if the payload length exceeds 255 bytes.
    pub async fn send_smart_home_request<const M: usize, const N: usize>(
        &mut self,
        cmd: u16,
        payload: Payload<N>,
    ) -> Result<Payload<M>, P::Error> {
        let len = N.try_into().map_err(|_| Error::InvalidArgument)?;

        self.send(Request::new(Command::RequestSmartHome, cmd, len).into())
            .await?;
        self.send(payload).await?;
        self.receive().await
    }

    /// Sends a payload to the port.
    ///
    /// The payload is split into chunks with an appended checksum.
    /// Chunks are sent sequentially, verifying the response code for every transmission.
    async fn send<const N: usize>(&mut self, payload: Payload<N>) -> Result<(), P::Error> {
        for chunk in payload.0.chunks(self.chunk_size as usize) {
            let checksum = Self::compute_checksum(chunk);
            let mut resp = [0xff];

            self.port.write_all(chunk).await?;
            self.port.write_all(&[checksum]).await?;
            self.port.read_exact(&mut resp).await?;

            match ResponseCode::from_repr(resp[0]) {
                Some(ResponseCode::Success) => Ok(()),
                Some(ResponseCode::IncorrectChecksum) => Err(Error::IncorrectChecksum),
                Some(ResponseCode::InvalidCommand) => Err(Error::InvalidCommand),
                None => Err(Error::InvalidResponse),
            }?;
        }

        Ok(())
    }

    /// Receives a payload from the port.
    ///
    /// Chunks of the payload are read and their checksums verified.
    /// A response code is sent for every received chunk.
    async fn receive<const N: usize>(&mut self) -> Result<Payload<N>, P::Error> {
        let mut payload = Payload([0x00; N]);

        for chunk in payload.0.chunks_mut(self.chunk_size as usize) {
            let mut checksum = [0x00];

            self.port.read_exact(chunk).await?;
            self.port.read_exact(&mut checksum).await?;

            if checksum[0] != Self::compute_checksum(chunk) {
                return Err(Error::IncorrectChecksum);
            }

            // Acknowledge reception of chunk
            // Sending other response codes here aborts the transfer
            self.port.write_all(&[ResponseCode::Success as u8]).await?;
        }

        Ok(payload)
    }

    /// Computes an 8-bit wrapping sum (modulo 256) over the provided data.
    fn compute_checksum(data: &[u8]) -> u8 {
        data.iter().map(|&x| Wrapping(x)).sum::<Wrapping<_>>().0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{MockPort, init_logger};
    use alloc::boxed::Box;
    use core::convert::Infallible;

    #[tokio::test]
    async fn new() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[]);

        Interface::new(&mut port).await?;

        assert_eq!(
            port.baud_rate,
            BaudRate::Baud2400.as_baud(),
            "port baud rate should be correct"
        );
        assert_eq!(
            port.parity,
            PortParity::Even,
            "port parity should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn lock() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.lock().await?;

        assert_eq!(
            port.write_buf,
            [0x10, 0x00, 0x00, 0x00, 0x10],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn query_software_id() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x75, 0x02, 0x77]);
        let mut intf = Interface::new(&mut port).await?;
        let id = intf.query_software_id().await?;

        assert_eq!(
            port.write_buf,
            [0x11, 0x00, 0x00, 0x02, 0x13, 0x00],
            "write buffer contents should be correct"
        );
        assert_eq!(id, 629, "software ID should be correct");

        Ok(())
    }

    #[tokio::test]
    async fn unlock_read_access() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.unlock_read_access(0xabcd).await?;

        assert_eq!(
            port.write_buf,
            [0x20, 0xcd, 0xab, 0x00, 0x98],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn unlock_smart_home_access() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.unlock_smart_home_access().await?;

        assert_eq!(
            port.write_buf,
            [0x21, 0x00, 0x00, 0x00, 0x21],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn read_memory() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[
            0x00, 0x11, 0x22, 0x33, 0x44, 0xaa, 0xab, 0xcd, 0xef, 0x99, 0x00, 0xde, 0xad, 0x8b,
        ]);
        let mut intf = Interface::new(&mut port).await?;
        let data: [u8; 10] = intf.read_memory(0xabcd).await?;

        assert_eq!(
            port.write_buf,
            [0x30, 0xcd, 0xab, 0x0a, 0xb2, 0x00, 0x00, 0x00],
            "write buffer contents should be correct"
        );
        assert_eq!(
            data,
            [0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad],
            "memory contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn read_memory_extended() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[
            0x00, 0x00, 0x11, 0x22, 0x33, 0x44, 0xaa, 0xab, 0xcd, 0xef, 0x99, 0x00, 0xde, 0xad,
            0x8b,
        ]);
        let mut intf = Interface::new(&mut port).await?;
        let data: [u8; 10] = intf.read_memory(0x1234_abcd).await?;

        assert_eq!(
            port.write_buf,
            [
                0x37, 0x34, 0x12, 0x00, 0x7d, 0x30, 0xcd, 0xab, 0x0a, 0xb2, 0x00, 0x00, 0x00
            ],
            "write buffer contents should be correct"
        );
        assert_eq!(
            data,
            [0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad],
            "memory contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn read_eeprom() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[
            0x00, 0x11, 0x22, 0x33, 0x44, 0xaa, 0xab, 0xcd, 0xef, 0x99, 0x00, 0xde, 0xad, 0x8b,
        ]);
        let mut intf = Interface::new(&mut port).await?;
        let data: [u8; 10] = intf.read_eeprom(0xabcd).await?;

        assert_eq!(
            port.write_buf,
            [0x31, 0xcd, 0xab, 0x0a, 0xb3, 0x00, 0x00, 0x00],
            "write buffer contents should be correct"
        );
        assert_eq!(
            data,
            [0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad],
            "EEPROM contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn query_max_baud_rate() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x80, 0x03, 0x83]);
        let mut intf = Interface::new(&mut port).await?;
        let rate = intf.query_max_baud_rate().await?;

        assert_eq!(
            port.write_buf,
            [0x38, 0x00, 0x00, 0x02, 0x3a, 0x00],
            "write buffer contents should be correct"
        );
        assert_eq!(rate, BaudRate::Baud38400, "baud rate should be correct");

        Ok(())
    }

    #[tokio::test]
    async fn unlock_full_access() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.unlock_full_access(0xabcd).await?;

        assert_eq!(
            port.write_buf,
            [0x32, 0xcd, 0xab, 0x00, 0xaa],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn write_memory() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x00, 0x00, 0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.write_memory(
            0xabcd,
            [0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad],
        )
        .await?;

        assert_eq!(
            port.write_buf,
            [
                0x40, 0xcd, 0xab, 0x0a, 0xc2, 0x11, 0x22, 0x33, 0x44, 0xaa, 0xab, 0xcd, 0xef, 0x99,
                0x00, 0xde, 0xad, 0x8b
            ],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn write_memory_extended() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x00, 0x00, 0x00, 0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.write_memory(
            0x1234_abcd,
            [0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad],
        )
        .await?;

        assert_eq!(
            port.write_buf,
            [
                0x37, 0x34, 0x12, 0x00, 0x7d, 0x40, 0xcd, 0xab, 0x0a, 0xc2, 0x11, 0x22, 0x33, 0x44,
                0xaa, 0xab, 0xcd, 0xef, 0x99, 0x00, 0xde, 0xad, 0x8b
            ],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn write_eeprom() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x00, 0x00, 0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.write_eeprom(
            0xabcd,
            [0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad],
        )
        .await?;

        assert_eq!(
            port.write_buf,
            [
                0x41, 0xcd, 0xab, 0x0a, 0xc3, 0x11, 0x22, 0x33, 0x44, 0xaa, 0xab, 0xcd, 0xef, 0x99,
                0x00, 0xde, 0xad, 0x8b
            ],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn jump_to_subroutine() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.jump_to_subroutine(0xabcd).await?;

        assert_eq!(
            port.write_buf,
            [0x42, 0xcd, 0xab, 0x00, 0xba],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn jump_to_subroutine_extended() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x00, 0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.jump_to_subroutine(0x1234_abcd).await?;

        assert_eq!(
            port.write_buf,
            [0x37, 0x34, 0x12, 0x00, 0x7d, 0x42, 0xcd, 0xab, 0x00, 0xba],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn halt() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.halt().await?;

        assert_eq!(
            port.write_buf,
            [0x45, 0x00, 0x00, 0x00, 0x45],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn set_baud_rate_2400() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.set_baud_rate(BaudRate::Baud2400).await?;

        assert_eq!(
            port.baud_rate,
            BaudRate::Baud2400.as_baud(),
            "port baud rate should be correct"
        );
        assert_eq!(
            port.write_buf,
            [0x46, 0x00, 0x00, 0x00, 0x46],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn set_baud_rate_9600() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.set_baud_rate(BaudRate::Baud9600).await?;

        assert_eq!(
            port.baud_rate,
            BaudRate::Baud9600.as_baud(),
            "port baud rate should be correct"
        );
        assert_eq!(
            port.write_buf,
            [0x47, 0x00, 0x00, 0x00, 0x47],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn set_chunk_size() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[
            0x00, 0x80, 0x80, 0x00, 0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad,
            0x35,
        ]);
        let mut intf = Interface::new(&mut port).await?;

        intf.set_chunk_size(128).await?;

        let data: [u8; 10] = intf.read_memory(0xabcd).await?;

        assert_eq!(
            port.write_buf,
            [
                0x4a, 0x80, 0x0, 0x1, 0xcb, 0x00, 0x30, 0xcd, 0xab, 0x0a, 0xb2, 0x00
            ],
            "write buffer contents should be correct"
        );
        assert_eq!(
            data,
            [0x11, 0x22, 0x33, 0x44, 0xab, 0xcd, 0xef, 0x99, 0xde, 0xad],
            "memory contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn set_baud_rate() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x02, 0x02]);
        let mut intf = Interface::new(&mut port).await?;

        intf.set_baud_rate(BaudRate::Baud19200).await?;

        // Actual baud rate is identical to requested rate
        assert_eq!(
            port.baud_rate,
            BaudRate::Baud19200.as_baud(),
            "port baud rate should be correct"
        );
        assert_eq!(
            port.write_buf,
            [0x4b, 0x02, 0x00, 0x01, 0x4e, 0x00],
            "write buffer contents should be correct"
        );

        let mut port = MockPort::new(&[0x00, 0x03, 0x03]);
        let mut intf = Interface::new(&mut port).await?;

        intf.set_baud_rate(BaudRate::Baud57600).await?;

        // Actual baud rate is different from requested rate
        assert_eq!(
            port.baud_rate,
            BaudRate::Baud38400.as_baud(),
            "port baud rate should be correct"
        );
        assert_eq!(
            port.write_buf,
            [0x4b, 0x04, 0x00, 0x01, 0x50, 0x00],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn reset() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00]);
        let mut intf = Interface::new(&mut port).await?;

        intf.reset().await?;

        assert_eq!(
            port.write_buf,
            [0x4e, 0x00, 0x00, 0x00, 0x4e],
            "write buffer contents should be correct"
        );

        Ok(())
    }

    #[tokio::test]
    async fn send_smart_home_request() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x00, 0x00, 0x00, 0x00, 0x00]);
        let mut intf = Interface::new(&mut port).await?;
        let resp: [u8; 2] = intf
            .send_smart_home_request(0x0001, [0x00, 0x03].into())
            .await?
            .into();

        assert_eq!(
            port.write_buf,
            [0x85, 0x01, 0x00, 0x02, 0x88, 0x00, 0x03, 0x03, 0x00],
            "write buffer contents should be correct"
        );
        assert_eq!(resp, [0x00, 0x00], "response should be correct");

        Ok(())
    }

    #[tokio::test]
    async fn error_invalid_argument() -> Result<(), Infallible> {
        static DATA: [u8; 65536] = [0x00; _];

        init_logger();

        let mut port = MockPort::new(&[]);
        let mut intf = Interface::new(&mut port).await?;
        let res: Result<[u8; 65536], _> = Box::pin(intf.read_memory(0xabcd)).await;

        assert_eq!(
            res.unwrap_err(),
            Error::InvalidArgument,
            "result should be invalid argument error"
        );

        let res = Box::pin(intf.write_memory(0xabcd, DATA)).await;

        assert_eq!(
            res.unwrap_err(),
            Error::InvalidArgument,
            "result should be invalid argument error"
        );

        Ok(())
    }

    #[tokio::test]
    async fn error_incorrect_checksum() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x01, 0x00, 0x11, 0xff]);
        let mut intf = Interface::new(&mut port).await?;
        let res = intf.lock().await;

        assert_eq!(
            res.unwrap_err(),
            Error::IncorrectChecksum,
            "result should be incorrect checksum error"
        );

        let res: Result<u8, _> = intf.read_memory(0xabcd).await;

        assert_eq!(
            res.unwrap_err(),
            Error::IncorrectChecksum,
            "result should be incorrect checksum error"
        );

        Ok(())
    }

    #[tokio::test]
    async fn error_invalid_command() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0x02]);
        let mut intf = Interface::new(&mut port).await?;
        let res = intf.lock().await;

        assert_eq!(
            res.unwrap_err(),
            Error::InvalidCommand,
            "result should be invalid command error"
        );

        Ok(())
    }

    #[tokio::test]
    async fn error_unknown_response_code() -> Result<(), Infallible> {
        init_logger();

        let mut port = MockPort::new(&[0xff]);
        let mut intf = Interface::new(&mut port).await?;
        let res = intf.halt().await;

        assert_eq!(
            res.unwrap_err(),
            Error::InvalidResponse,
            "result should be invalid response error"
        );

        Ok(())
    }
}
