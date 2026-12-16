use lettre::{
    message::{header::ContentType, Attachment, MultiPart, SinglePart},
    transport::smtp::authentication::Credentials,
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
};

fn transport(user: &str, password: &str) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let password: String = password.chars().filter(|c| !c.is_whitespace()).collect();
    Ok(AsyncSmtpTransport::<Tokio1Executor>::relay("smtp.gmail.com")
        .map_err(|e| e.to_string())?
        .credentials(Credentials::new(user.to_string(), password))
        .build())
}

pub async fn test(user: &str, password: &str) -> Result<(), String> {
    match transport(user, password)?.test_connection().await {
        Ok(true) => Ok(()),
        Ok(false) => Err("Gmail did not answer".into()),
        Err(e) => Err(format!("Gmail login failed: {e}")),
    }
}

pub async fn send(user: &str, password: &str, to: &str, subject: &str, body: &str, pdf: &str) -> Result<(), String> {
    let file = std::fs::read(pdf).map_err(|e| format!("resume PDF missing: {e}"))?;
    let name = std::path::Path::new(pdf).file_name().and_then(|n| n.to_str()).unwrap_or("Resume.pdf").to_string();
    let message = Message::builder()
        .from(user.parse().map_err(|_| "Your Gmail address is not valid")?)
        .to(to.trim().parse().map_err(|_| "The recipient address is not valid")?)
        .subject(subject)
        .multipart(
            MultiPart::mixed()
                .singlepart(SinglePart::builder().header(ContentType::TEXT_PLAIN).body(body.to_string()))
                .singlepart(Attachment::new(name).body(file, ContentType::parse("application/pdf").map_err(|e| e.to_string())?)),
        )
        .map_err(|e| e.to_string())?;
    transport(user, password)?.send(message).await.map_err(|e| format!("Sending failed: {e}"))?;
    Ok(())
}
