#![no_std]

use core::{
    error::Error,
    fmt::{Display, Formatter},
};
use embassy_time::{Duration, TimeoutError, Timer, WithTimeout};
use esp_hal::{
    Async,
    gpio::{AnyPin, Input, InputConfig, Level, Output, OutputConfig},
    uart::{Config, ConfigError, Instance, IoError, Parity, RxError, TxError, Uart},
};
use freemdu::{Port, PortParity};

#[macro_export]
macro_rules! num_from_env {
    ($name:literal, $type:ty) => {
        match <$type>::from_str_radix(env!($name), 10) {
            Ok(val) => val,
            Err(_) => panic!("failed to parse environment variable as number"),
        }
    };
}

#[derive(Debug)]
pub enum OpticalPortError {
    Io(IoError),
    Config(ConfigError),
    Timeout,
}

impl Display for OpticalPortError {
    fn fmt(&self, f: &mut Formatter) -> core::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "input/output error: {err}"),
            Self::Config(err) => write!(f, "configuration error: {err}"),
            Self::Timeout => write!(f, "timeout error"),
        }
    }
}

impl Error for OpticalPortError {}

impl From<IoError> for OpticalPortError {
    fn from(err: IoError) -> Self {
        Self::Io(err)
    }
}

impl From<RxError> for OpticalPortError {
    fn from(err: RxError) -> Self {
        Self::Io(err.into())
    }
}

impl From<TxError> for OpticalPortError {
    fn from(err: TxError) -> Self {
        Self::Io(err.into())
    }
}

impl From<ConfigError> for OpticalPortError {
    fn from(err: ConfigError) -> Self {
        Self::Config(err)
    }
}

impl From<TimeoutError> for OpticalPortError {
    fn from(_err: TimeoutError) -> Self {
        Self::Timeout
    }
}

pub struct OpticalPort<'a> {
    uart: Uart<'a, Async>,
}

impl OpticalPort<'_> {
    // Timeout for read and write operations
    const TIMEOUT: Duration = Duration::from_secs(1);

    // Delay for UART configuration changes
    const CFG_DELAY: Duration = Duration::from_millis(5);

    pub async fn read(&mut self, buf: &mut [u8]) -> Result<usize, OpticalPortError> {
        // Retry on error
        loop {
            if let Ok(len) = self.uart.read_async(buf).await {
                return Ok(len);
            }
        }
    }

    pub async fn write(&mut self, buf: &[u8]) -> Result<usize, OpticalPortError> {
        let len = self.uart.write_async(buf).await?;

        // Discard data that is read back by the optical receiver
        for _ in 0..len {
            self.read(&mut [0x00]).await?;
        }

        Ok(len)
    }
}

impl Port for OpticalPort<'_> {
    type Error = OpticalPortError;

    async fn configure(&mut self, baud_rate: u32, parity: PortParity) -> Result<(), Self::Error> {
        let parity = match parity {
            PortParity::None => Parity::None,
            PortParity::Even => Parity::Even,
            PortParity::Odd => Parity::Odd,
        };

        self.uart.apply_config(
            &Config::default()
                .with_baudrate(baud_rate)
                .with_parity(parity),
        )?;

        Timer::after(Self::CFG_DELAY).await;

        Ok(())
    }

    async fn read_exact(&mut self, buf: &mut [u8]) -> Result<(), Self::Error> {
        Ok(self
            .uart
            .read_exact_async(buf)
            .with_timeout(Self::TIMEOUT)
            .await??)
    }

    async fn write_all(&mut self, mut buf: &[u8]) -> Result<(), Self::Error> {
        async {
            while !buf.is_empty() {
                match self.write(buf).await {
                    Ok(n) => buf = &buf[n..],
                    Err(err) => return Err(err),
                }
            }

            Ok(())
        }
        .with_timeout(Self::TIMEOUT)
        .await?
    }
}

#[must_use]
pub fn new_status_led<'a>() -> Output<'a> {
    const PIN: u8 = num_from_env!("PIN_LED_STATUS", u8);
    let led = unsafe { AnyPin::steal(PIN) };

    Output::new(led, Level::High, OutputConfig::default())
}

pub fn new_optical_port<'a>(uart: impl Instance + 'a) -> Result<OpticalPort<'a>, ConfigError> {
    const PIN_RX: u8 = num_from_env!("PIN_OPTICAL_RX", u8);
    const PIN_TX: u8 = num_from_env!("PIN_OPTICAL_TX", u8);
    let rx = Input::new(unsafe { AnyPin::steal(PIN_RX) }, InputConfig::default());
    let tx = Output::new(
        unsafe { AnyPin::steal(PIN_TX) },
        Level::Low,
        OutputConfig::default(),
    );
    let cfg = Config::default()
        .with_baudrate(2400)
        .with_parity(Parity::Even);
    let uart = Uart::new(uart, cfg)?
        .with_rx(rx.peripheral_input().with_input_inverter(true))
        .with_tx(tx.into_peripheral_output().with_output_inverter(true))
        .into_async();

    Ok(OpticalPort { uart })
}
