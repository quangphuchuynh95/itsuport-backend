use super::*;

fn config(format: LogFormat, level: &str) -> LogConfig {
    LogConfig {
        format,
        level: level.to_owned(),
    }
}

#[test]
fn builds_json_and_pretty_subscribers() -> anyhow::Result<()> {
    for format in [LogFormat::Json, LogFormat::Pretty] {
        let subscriber = subscriber(&config(format, "info,itsuport_backend=debug"))?;
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("request", request_id = "r-1");
            let _entered = span.enter();
            tracing::info!(answer = 42, "telemetry test line");
        });
    }
    Ok(())
}

#[test]
fn invalid_level_is_an_error_naming_the_value() {
    let result = subscriber(&config(LogFormat::Json, "info,=[{"));
    assert!(matches!(&result, Err(TelemetryError::InvalidLevel { level, .. }) if level == "info,=[{"));
}

#[test]
fn init_installs_once_then_refuses() -> anyhow::Result<()> {
    // The only test that touches the global subscriber.
    let config = config(LogFormat::Json, "warn");
    init(&config)?;
    assert!(matches!(init(&config), Err(TelemetryError::AlreadyInstalled(_))));
    Ok(())
}
