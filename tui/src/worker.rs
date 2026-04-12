use anyhow::Context;
use freemdu::{
    device::{Action, Device, DeviceKind, Error, Property, PropertyKind, Result, Value},
    legacy,
    serial::NativePort,
};
use log::debug;
use tokio::{
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    task::{self, JoinHandle},
    time::{self, Duration},
};

// Delay between device connection attempts
const DEVICE_CONNECT_INTERVAL: Duration = Duration::from_secs(4);

#[derive(Debug)]
pub enum Request {
    QueryProperties(PropertyKind),
    TriggerAction(&'static Action, Option<String>),
}

#[derive(Debug)]
pub enum Response {
    DeviceConnected {
        software_id: u16,
        kind: DeviceKind,
        actions: &'static [Action],
        tx: UnboundedSender<Request>,
    },
    DeviceDisconnected,
    PropertiesQueried(PropertyKind, Vec<(&'static Property, Value)>),
    InvalidActionArgument(&'static Action),
    InvalidActionState(&'static Action),
}

pub struct Worker<'a, E> {
    dev: Box<dyn Device<Error = E> + 'a>,
    tx: &'a UnboundedSender<Response>,
}

pub fn spawn(
    mut port: NativePort,
    max_baud_rate: u32,
) -> (UnboundedReceiver<Response>, JoinHandle<anyhow::Result<()>>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let handle = task::spawn_local(async move {
        loop {
            // Automatically reconnect in case of failure
            match legacy::connect(&mut port, max_baud_rate).await {
                Ok(dev) => {
                    let mut worker = Worker { dev, tx: &tx };

                    match worker.run().await {
                        Ok(()) => {}
                        Err(Error::Protocol(err)) => {
                            debug!("Failed to communicate with device: {err:#}");
                        }
                        Err(err) => return Err(err.into()),
                    }
                }
                Err(Error::Protocol(err)) => {
                    debug!("Failed to connect to device: {err:#}");
                }
                Err(err) => return Err(err).context("Failed to connect to device"),
            }

            time::sleep(DEVICE_CONNECT_INTERVAL).await;
        }
    });

    (rx, handle)
}

impl<E: core::error::Error + Send + Sync + 'static> Worker<'_, E> {
    async fn run(&mut self) -> Result<(), E> {
        let (dev_tx, mut dev_rx) = mpsc::unbounded_channel();

        let _ = self.tx.send(Response::DeviceConnected {
            software_id: self.dev.software_id(),
            kind: self.dev.kind(),
            actions: self.dev.actions(),
            tx: dev_tx,
        });

        // Handle incoming commands from device channel
        while let Some(cmd) = dev_rx.recv().await {
            match cmd {
                Request::QueryProperties(kind) => self.query_properties(kind).await,
                Request::TriggerAction(action, param) => {
                    self.trigger_action(action, param.as_deref()).await
                }
            }
            .inspect_err(|_| {
                let _ = self.tx.send(Response::DeviceDisconnected);
            })?;
        }

        Ok(())
    }

    async fn query_properties(&mut self, kind: PropertyKind) -> Result<(), E> {
        let mut data = Vec::new();

        for prop in self
            .dev
            .properties()
            .iter()
            .filter(|prop| prop.kind == kind)
        {
            let val = self.dev.query_property(prop).await?;

            data.push((prop, val));
        }

        let _ = self.tx.send(Response::PropertiesQueried(kind, data));

        Ok(())
    }

    async fn trigger_action(
        &mut self,
        action: &'static Action,
        param: Option<&str>,
    ) -> Result<(), E> {
        match self.dev.trigger_action(action, param).await {
            Err(Error::InvalidArgument) => {
                let _ = self.tx.send(Response::InvalidActionArgument(action));
            }
            Err(Error::InvalidState) => {
                let _ = self.tx.send(Response::InvalidActionState(action));
            }
            res => res?,
        }

        Ok(())
    }
}
