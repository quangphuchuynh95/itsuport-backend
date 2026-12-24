//! A load measurement, run by hand (playbooks/load-test.md).

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Context;
use serde_json::json;

use crate::common::{ChatClient, EMPLOYEE, HANDLER, ORIGIN, TestApp};

const EMPLOYEES: usize = 100;
const MESSAGES: usize = 5;

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    let index = (sorted.len() * percent / 100).min(sorted.len().saturating_sub(1));
    sorted.get(index).copied().unwrap_or_default()
}

fn report(name: &str, mut times: Vec<Duration>) {
    times.sort_unstable();
    let [p50, p95, max] = [50, 95, 100].map(|percent| percentile(&times, percent));
    eprintln!("{name}: n={} p50={p50:?} p95={p95:?} max={max:?}", times.len());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, not a check"]
async fn many_employees_report_at_once() -> anyhow::Result<()> {
    let app = Arc::new(TestApp::new().await?);
    let address = app.serve().await?;
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let worker = tokio::spawn(app.worker.clone().run(
        async {
            let _ = stopped.await;
        },
        Duration::from_secs(5),
    ));
    let handler = app.user(HANDLER).await?;
    let started = Instant::now();
    let mut employees = tokio::task::JoinSet::new();
    for _ in 0..EMPLOYEES {
        let user = app.user(EMPLOYEE).await?;
        let conversation = app.conversation(&user).await?;
        let address = address.clone();
        employees.spawn(async move {
            let mut chat = ChatClient::connect(&address, &user, &conversation, ORIGIN).await?;
            chat.resume(0).await?;
            let mut acks = Vec::new();
            for _ in 0..MESSAGES {
                let sent = Instant::now();
                let ack = chat.say("The VPN drops every hour").await?;
                anyhow::ensure!(ack["type"] == "ack", "{ack}");
                acks.push(sent.elapsed());
                while chat.until("message.created").await?.last().context("empty")?["data"]["role"] != "assistant" {}
            }
            anyhow::Ok(acks)
        });
    }
    let (mut acks, mut boards) = (Vec::new(), Vec::new());
    loop {
        tokio::select! {
            joined = employees.join_next() => match joined {
                Some(result) => acks.extend(result??),
                None => break,
            },
            () = tokio::time::sleep(Duration::from_millis(50)) => {
                let asked = Instant::now();
                let path = "/api/v1/tickets/board";
                let (status, _) = app.call(axum::http::Method::GET, path, Some(&handler), json!({})).await?;
                anyhow::ensure!(status == 200);
                boards.push(asked.elapsed());
            }
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    let messages = u32::try_from(EMPLOYEES * MESSAGES)?;
    eprintln!("{EMPLOYEES} sockets, {messages} messages answered in {seconds:.1} s");
    eprintln!("{:.0} answered messages per second", f64::from(messages) / seconds);
    report("ack", acks);
    report("board", boards);
    let _ = stop.send(());
    worker.await?;
    Ok(())
}
