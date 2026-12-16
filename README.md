# Job Apply

Desktop app that turns a job post into a reviewed application: tailored resume, cover letter, then send by Gmail or open WhatsApp.

## Run

    cargo tauri dev

## Build an installer

    cargo tauri build

Needs Rust, the Tauri CLI, Google Chrome or Edge (for PDFs) and one model provider.

## Use

1. Settings: choose your resume (HTML keeps its design; a PDF is rebuilt in a clean layout, or can be attached unchanged), pick a provider, add your Gmail address and app password, then press Parse resume.
2. New: paste LinkedIn links or a job description.
3. Review: edit, ask for changes, then Approve and send.

A phone number in the post selects WhatsApp. WhatsApp opens with the message filled in; you attach the PDF and press send.
