//! Drawing the page about the user's other devices.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::{Id, RichText, TextEdit};
use knowlify_sync::engine::{Contact, DeviceStatus, Pairing, Status};

use crate::app::{Action, DevicesPage};
use crate::devices::{Ask, State};
use crate::lang::tr;

const CODE_ID: &str = "device code";
const ADDRESS_ID: &str = "device address";

/// How many digits a code has.
const DIGITS: usize = 6;

/// Whether `id` is one of the text fields here.
pub fn is_field(id: Id) -> bool {
    id == Id::unique(CODE_ID) || id == Id::unique(ADDRESS_ID)
}

/// Draws the page.
pub fn show(ctx: &egui::Context, page: &DevicesPage, state: &State, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(Id::unique("devices")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(tr("My devices"));
        let turn_on = |ui: &mut egui::Ui, label, actions: &mut Vec<Action>| {
            if ui.button(tr(label)).clicked() {
                actions.push(Action::Devices(Ask::TurnOn(true)));
            }
        };
        match state {
            State::Off => {
                ui.label(tr("Your tablet and your computers can have the same notes. They exchange them directly \
                     with each other when they are in the same Wi-Fi and Knowlify is open on both. There is \
                     no account, and nothing goes to the internet."));
                ui.weak(tr("If your computer asks whether Knowlify may use the network, please allow it."));
                turn_on(ui, "Turn on", actions);
            }
            State::OtherVault(vault) => {
                ui.label(tr(format!(
                    "The notes that are the same on all devices are in the folder {}. This is another folder.",
                    vault.display()
                )));
                turn_on(ui, "Use this folder instead", actions);
            }
            State::Failed(reason) => {
                ui.colored_label(ui.visuals().warn_fg_color, tr(reason.as_str()));
                turn_on(ui, "Try again", actions);
            }
            State::On(status) => on(ui, page, status, actions),
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr("Close")).clicked() {
                actions.push(Action::CloseDevices);
            }
            if !matches!(state, State::Off | State::OtherVault(_)) && ui.button(tr("Turn off")).clicked() {
                actions.push(Action::Devices(Ask::TurnOn(false)));
            }
        });
    });
    if modal.should_close() {
        actions.push(Action::CloseDevices);
    }
}

fn on(ui: &mut egui::Ui, page: &DevicesPage, status: &Status, actions: &mut Vec<Action>) {
    for device in &status.devices {
        ui.horizontal(|ui| {
            ui.strong(&device.name);
            ui.weak(tr(contact(device, SystemTime::now())));
            let button = ui.small_button(tr("Forget"));
            if button
                .on_hover_text(tr(
                    "Never exchange notes with it again. Its notes stay as they are.",
                ))
                .clicked()
            {
                actions.push(Action::Devices(Ask::Forget(device.id.clone())));
            }
        });
    }
    // The times above go on.
    ui.ctx().request_repaint_after(Duration::from_secs(20));
    for problem in &status.problems {
        ui.colored_label(ui.visuals().warn_fg_color, tr(problem.as_str()));
    }
    if !status.devices.is_empty() {
        ui.separator();
    }
    let cancel = |ui: &mut egui::Ui, label, actions: &mut Vec<Action>| {
        if ui.button(tr(label)).clicked() {
            actions.push(Action::Devices(Ask::EndPairing));
        }
    };
    match &status.pairing {
        Pairing::Idle => connect(ui, page, status, actions),
        Pairing::Showing(code) => {
            ui.label(tr(
                "Open Knowlify on the other device, go to “My devices” and type this code:",
            ));
            let (left, right) = code.split_at_checked(DIGITS / 2).unwrap_or((code, ""));
            ui.label(RichText::new(format!("{left} {right}")).size(36.0).strong());
            ui.weak(tr(format!(
                "If it is not found there, type this address too: {}",
                status.addresses.join(&tr(" or "))
            )));
            cancel(ui, "Cancel", actions);
        }
        Pairing::Searching => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(tr("Looking for the other device…"));
            });
            cancel(ui, "Cancel", actions);
        }
        Pairing::Done(name) => {
            ui.label(tr(format!(
                "Connected with {name}. The notes are now exchanged."
            )));
            cancel(ui, "OK", actions);
        }
        Pairing::Failed(reason) => {
            ui.colored_label(ui.visuals().warn_fg_color, tr(reason.as_str()));
            cancel(ui, "Back", actions);
        }
    }
}

fn connect(ui: &mut egui::Ui, page: &DevicesPage, status: &Status, actions: &mut Vec<Action>) {
    ui.label(tr(if status.devices.is_empty() {
        "Connect your first device: show a code on one device and type it on the other."
    } else {
        "Connect another device: show a code on one device and type it on the other."
    }));
    if ui.button(tr("Show a code here")).clicked() {
        actions.push(Action::Devices(Ask::ShowCode));
    }
    let (mut code, mut address) = (page.code.clone(), page.address.clone());
    let mut is_typed = false;
    ui.horizontal(|ui| {
        let field = TextEdit::singleline(&mut code)
            .id(Id::unique(CODE_ID))
            .hint_text(tr("Code from the other device"))
            .desired_width(200.0);
        is_typed |= ui.add(field).changed();
        let is_complete = code.chars().filter(char::is_ascii_digit).count() == DIGITS;
        let button = ui.add_enabled(is_complete, egui::Button::new(tr("Connect")));
        if button.clicked() {
            actions.push(Action::Devices(Ask::EnterCode(
                code.clone(),
                address.clone(),
            )));
        }
    });
    let field = TextEdit::singleline(&mut address)
        .id(Id::unique(ADDRESS_ID))
        .hint_text(tr("Its address, only if it is not found"))
        .desired_width(270.0);
    is_typed |= ui.add(field).changed();
    if is_typed {
        actions.push(Action::DevicesTyped(code, address));
    }
}

/// In words how it stands with a device.
fn contact(device: &DeviceStatus, now: SystemTime) -> String {
    let last = device.last.and_then(|ms| u64::try_from(ms).ok());
    let last = last.map(|ms| UNIX_EPOCH + Duration::from_millis(ms));
    let ago = last.map(|t| now.duration_since(t).unwrap_or_default().as_secs() / 60);
    let ago = match ago {
        None => {
            return match device.contact {
                Contact::Busy => "exchanging notes…".to_owned(),
                Contact::Present => "connected".to_owned(),
                Contact::Away => "not there right now".to_owned(),
            }
        }
        Some(0) => "just now".to_owned(),
        Some(1) => "a minute ago".to_owned(),
        Some(minutes @ 2..60) => format!("{minutes} minutes ago"),
        Some(60..120) => "an hour ago".to_owned(),
        Some(minutes @ 120..2880) => format!("{} hours ago", minutes / 60),
        Some(minutes) => format!("{} days ago", minutes / 1440),
    };
    match device.contact {
        Contact::Busy => "exchanging notes…".to_owned(),
        Contact::Present => format!("connected, last exchange {ago}"),
        Contact::Away => format!("not there right now, last exchange {ago}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_described_in_words() {
        let text = |contact_: Contact, last: Option<i64>, minutes: u64| {
            let device = DeviceStatus {
                id: String::new(),
                name: String::new(),
                contact: contact_,
                last,
            };
            contact(&device, UNIX_EPOCH + Duration::from_secs(minutes * 60))
        };
        assert_eq!(text(Contact::Away, None, 0), "not there right now");
        assert_eq!(
            text(Contact::Present, Some(0), 0),
            "connected, last exchange just now"
        );
        assert_eq!(
            text(Contact::Away, Some(0), 59),
            "not there right now, last exchange 59 minutes ago"
        );
        assert!(text(Contact::Away, Some(0), 60).ends_with("an hour ago"));
        assert!(text(Contact::Away, Some(0), 125).ends_with("2 hours ago"));
        assert!(text(Contact::Away, Some(0), 5000).ends_with("3 days ago"));
        // A clock that was put back.
        assert!(text(Contact::Away, Some(120_000), 1).ends_with("just now"));
    }
}
