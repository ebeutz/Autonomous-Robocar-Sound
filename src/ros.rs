//! Optional ROS 2 bridge: speaks every `std_msgs/msg/String` published on `/tts_request`.

use std::error::Error;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use futures::executor::LocalPool;
use futures::task::LocalSpawnExt;
use futures::{StreamExt, future};
use r2r::QosProfile;

use crate::audio::{Audio, Outcome};

pub fn spawn(audio: Arc<Audio>) {
    let spawned = thread::Builder::new()
        .name("ros-bridge".into())
        .spawn(move || {
            if let Err(e) = run(audio) {
                eprintln!("ROS 2 bridge stopped: {e}");
            }
        });
    if let Err(e) = spawned {
        eprintln!("Could not start ROS 2 bridge: {e}");
    }
}

fn run(audio: Arc<Audio>) -> Result<(), Box<dyn Error>> {
    let ctx = r2r::Context::create()?;
    let mut node = r2r::Node::create(ctx, "phone_audio", "")?;
    let requests =
        node.subscribe::<r2r::std_msgs::msg::String>("/tts_request", QosProfile::default())?;

    let mut pool = LocalPool::new();
    pool.spawner().spawn_local(requests.for_each(move |msg| {
        let outcome = audio.speak(&msg.data);
        if outcome != Outcome::Accepted {
            eprintln!("Ignored /tts_request message: {}", outcome.message());
        }
        future::ready(())
    }))?;

    loop {
        node.spin_once(Duration::from_millis(100));
        pool.run_until_stalled();
    }
}
