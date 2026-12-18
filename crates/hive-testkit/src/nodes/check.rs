//! The check across the test landscape, and first what it refuses before it sends any command.
//!
//! **Before any command** the runner reads the landscape and asks the carrier for its nodes. It
//! refuses the whole landscape where the carrier's list does not hold this computer
//! ([`admit_landscape`]): the carrier runs a command only on a node of the organisation of the
//! node that sends it, so the file is one of another organisation. It refuses, and sends nothing
//! to, a node of the landscape that lacks the tag `hive-test` there or at the carrier, whose name
//! the carrier lists for no device or for two, a name or another name of a device alike, or that
//! the carrier does not see now ([`admit`]). A node of WSL is held to these through its node of
//! Windows, which the carrier reaches. A refused node is a row of the results with its reason,
//! which names no node.

use super::TEST_TAG;
use super::carrier::Device;
use super::landscape::Node;
use super::remote::carrier_name;

/// Whether the carrier's list, of the organisation of the landscape, holds this computer, or why
/// the runner refuses the whole landscape.
pub fn admit_landscape(devices: &[Device]) -> Result<(), String> {
    if devices.iter().any(|device| device.this) {
        Ok(())
    } else {
        Err(
            "the carrier's list of the organisation of the landscape does not hold this computer: run the file from a node of that organisation"
                .to_owned(),
        )
    }
}

/// Whether the runner may send `node` a command, by the carrier's list, or why it sends it
/// nothing: the module doc.
pub fn admit(node: &Node, devices: &[Device]) -> Result<(), String> {
    if !node.tags.all.iter().any(|tag| tag == TEST_TAG) {
        return Err(format!("the landscape does not tag the node `{TEST_TAG}`"));
    }
    let name = carrier_name(node);
    let whose = if node.through.is_some() {
        "its node of Windows"
    } else {
        "the node"
    };
    let listed: Vec<&Device> = devices
        .iter()
        .filter(|device| {
            alike(&device.id, name)
                || alike(&device.name, name)
                || device.aliases.iter().any(|alias| alike(alias, name))
        })
        .collect();
    let device = match listed.as_slice() {
        [] => {
            return Err(format!(
                "the carrier lists no device by the name of {whose}"
            ));
        }
        [device] => *device,
        more => {
            return Err(format!(
                "the carrier lists {} devices by the name of {whose}",
                more.len()
            ));
        }
    };
    if !device.tags.iter().any(|tag| tag == TEST_TAG) {
        return Err(format!("the carrier does not tag {whose} `{TEST_TAG}`"));
    }
    if !device.online {
        return Err(format!("the carrier does not see {whose} now"));
    }
    Ok(())
}

/// Whether a name or an id that the carrier lists stands for the node of `name`: the two alike
/// without case, after one dot at the end is taken from each, or a short name alike with the first
/// label of a full name, either way: a short name of the landscape and a full name that the carrier
/// lists, or a full name of the landscape and a short name that the carrier lists. An address is
/// never a full name.
fn alike(listed: &str, name: &str) -> bool {
    fn bare(text: &str) -> &str {
        text.strip_suffix('.').unwrap_or(text)
    }
    let (listed, name) = (bare(listed), bare(name));
    if name.is_empty() {
        return false;
    }
    listed.eq_ignore_ascii_case(name) || first_label(name, listed) || first_label(listed, name)
}

/// Whether `short`, a name of one label, is the first label of `full`, a full name that is no
/// address.
fn first_label(short: &str, full: &str) -> bool {
    !short.is_empty()
        && !short.contains('.')
        && full.contains('.')
        && full.parse::<std::net::IpAddr>().is_err()
        && full
            .split('.')
            .next()
            .is_some_and(|label| label.eq_ignore_ascii_case(short))
}
