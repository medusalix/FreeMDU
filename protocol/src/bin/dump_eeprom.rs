use clap::Parser;
use std::{
    error::Error,
    fs::OpenOptions,
    io::{Seek, SeekFrom, Write},
    num::ParseIntError,
};

#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    /// Start address (hex format, e.g. `0x0000`).
    #[arg(short, long, value_parser = parse_hex, default_value = "0x0000")]
    start: u16,
    /// End address (hex format, e.g. `0x07ff`).
    #[arg(short, long, value_parser = parse_hex, default_value = "0x07ff")]
    end: u16,
    /// Use byte addressing instead of word addressing (for newer appliances).
    #[arg(short, long, default_value = "false")]
    byte_addressing: bool,
    /// Output filename.
    #[arg(short, long, default_value = "eeprom_dump.bin")]
    output: String,
    /// Maximum baud rate for device communication (e.g. 19200 baud).
    #[arg(short, long, value_name = "RATE", default_value = "2400")]
    max_baud_rate: u32,
    /// Serial port path (e.g. /dev/ttyACM0).
    serial_port: String,
}

fn parse_hex(num: &str) -> Result<u32, ParseIntError> {
    // Remove underscores
    let num = num.replace('_', "");

    // Convert into u32 without 0x prefix
    u32::from_str_radix(num.strip_prefix("0x").unwrap_or(&num), 16)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    env_logger::init();

    let args = Args::parse();

    let mut port = freemdu::serial::open(&args.serial_port)?;
    let mut intf = freemdu::legacy::connect(&mut port, args.max_baud_rate)
        .await?
        .into_interface();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&args.output)?;

    // Resume dumping process if previously interrupted
    let offset: u16 = file.seek(SeekFrom::End(0))?.try_into()?;

    for addr in (args.start + offset..=args.end).step_by(0x80) {
        let addr = if args.byte_addressing { addr } else { addr / 2 };

        println!("Reading EEPROM address {addr:04x}");

        let data: [u8; 0x80] = intf.read_eeprom(addr).await?;

        file.write_all(&data)?;
    }

    Ok(())
}
