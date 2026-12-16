# Job Apply

Desktop app that turns a job post into a reviewed application: tailored resume, cover letter, then send by Gmail or open WhatsApp.

## Run

    cargo tauri dev

## Build an installer

    cargo tauri build

Needs Rust, the Tauri CLI, Google Chrome or Edge (for PDFs) and one model provider.

## Release

GitHub Actions builds installers for macOS (Intel and Apple Silicon), Windows and Linux and attaches them to a GitHub release. Raise `version` in `src-tauri/tauri.conf.json`, commit, then:

    git tag v0.2.0
    git push origin main v0.2.0

The installers are not signed with a developer certificate. On macOS, after copying the app to Applications, run `xattr -cr "/Applications/Job Apply.app"` once. On Windows, choose More info, then Run anyway.

## Use

1. Settings: choose your resume (HTML keeps its design; a PDF is rebuilt in a clean layout, or can be attached unchanged), pick a provider, add your Gmail address and app password, then press Parse resume.
2. New: paste LinkedIn links or a job description.
3. Review: edit, ask for changes, then Approve and send.

A phone number in the post selects WhatsApp. WhatsApp opens with the message filled in; you attach the PDF and press send.
