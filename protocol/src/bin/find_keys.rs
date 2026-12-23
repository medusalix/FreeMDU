use clap::Parser;
use freemdu::{legacy::diagnostic::Interface, serial::NativePort};
use std::{error::Error, time::Duration};
use tokio::time;

const KNOWN_KEYS: [(u16, u16); 10] = [
    (0x43ea, 0x1f02),
    (0xb4ee, 0x4e83),
    (0x1234, 0x5678),
    (0x2b67, 0x8235),
    (0x04d2, 0x162e),
    (0x2e69, 0x3e3b),
    (0x15a8, 0x703d),
    (0xbde7, 0x902f),
    (0x8542, 0x6567),
    (0x0809, 0x5804),
];

const UNLOCK_TIMEOUT: Duration = Duration::from_millis(500);
const ERROR_RETRY_DELAY: Duration = Duration::from_secs(4);
const CHECK_TIMEOUT: Duration = Duration::from_millis(100);

#[derive(Parser, Debug)]
#[command(version, about)]
struct Args {
    /// Serial port path (e.g. /dev/ttyACM0).
    serial_port: String,
}

async fn try_known_keys(intf: &mut Interface<NativePort>) -> Result<(u16, u16), Box<dyn Error>> {
    println!("Trying known access keys...");

    for (read_key, full_key) in KNOWN_KEYS {
        if check_read_key(intf, read_key).await.is_ok()
            && check_both_keys(intf, read_key, full_key).await.is_ok()
        {
            return Ok((read_key, full_key));
        }
    }

    Err("Failed to find known key".into())
}

async fn try_key_combinations(
    intf: &mut Interface<NativePort>,
) -> Result<(u16, u16), Box<dyn Error>> {
    println!("Trying all access key combinations...");

    for read_key in 0x0000..=0xffff {
        if check_read_key(intf, read_key).await.is_ok() {
            for full_key in 0x0000..=0xffff {
                if check_both_keys(intf, read_key, full_key).await.is_ok() {
                    return Ok((read_key, full_key));
                }
            }

            return Err("Failed to find full access key".into());
        }
    }

    Err("Failed to find read access key".into())
}

async fn check_read_key(intf: &mut Interface<NativePort>, key: u16) -> Result<(), Box<dyn Error>> {
    println!("Checking read access key: {key:04x}");

    while let Err(err) = time::timeout(UNLOCK_TIMEOUT, async {
        intf.query_software_id().await?;
        intf.unlock_read_access(key).await
    })
    .await
    {
        eprintln!("Error: {err}");
        time::sleep(ERROR_RETRY_DELAY).await;
    }

    // Check if read access was successfully unlocked
    time::timeout(CHECK_TIMEOUT, intf.read_memory::<u8, _>(0x0000)).await??;

    Ok(())
}

async fn check_both_keys(
    intf: &mut Interface<NativePort>,
    read_key: u16,
    full_key: u16,
) -> Result<(), Box<dyn Error>> {
    println!("Checking read & full access keys: {read_key:04x}, {full_key:04x}");

    while let Err(err) = time::timeout(UNLOCK_TIMEOUT, async {
        intf.query_software_id().await?;
        intf.unlock_read_access(read_key).await?;
        intf.unlock_full_access(full_key).await
    })
    .await
    {
        eprintln!("Error: {err}");
        time::sleep(ERROR_RETRY_DELAY).await;
    }

    // Check if full access was successfully unlocked
    time::timeout(CHECK_TIMEOUT, intf.halt()).await??;

    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    env_logger::init();

    let args = Args::parse();

    let port = freemdu::serial::open(&args.serial_port)?;
    let mut intf = Interface::new(port).await?;
    let id = intf.query_software_id().await?;

    println!("Found device with software ID {id}");

    let (read_key, full_key) = match try_known_keys(&mut intf).await {
        Ok(keys) => keys,
        Err(_) => try_key_combinations(&mut intf).await?,
    };

    println!("Found keys: {read_key:04x}, {full_key:04x}");

    Ok(())
}
