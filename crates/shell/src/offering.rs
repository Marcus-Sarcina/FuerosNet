//! **A package offered for installation, as the person is shown it and as
//! it fills the install** (`light-client-requirements.md` §10;
//! `rhtn_client::offering`).
//!
//! The kernel reads the link and refuses what is not an offering. What is
//! here is what follows: what the person is told of what they would be
//! admitting, what the two fields they may change start as, and the hints
//! the install's own form is opened with. **It fills a form and installs
//! nothing**: the act is made on the act's screen, where the person
//! confirms every value ([`crate::acts`]).
//!
//! The words and the port a silent offering is given are the phone's
//! [author, 2026-11-29: "Android wins"].

use crate::acts::{Given, form};

/// Where a package listens on its machine's loopback where the offering
/// suggests no port.
pub const DEFAULT_PORT: u16 = 7460;

/// An offering, as the kernel read it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Offered {
    /// What its distributor calls it: a claim, and nothing checked.
    pub name: String,
    /// The image the machine would pull.
    pub image: String,
    /// The authority suggested for it.
    pub authority: String,
    /// The port suggested, where one is.
    pub port: Option<u16>,
    /// The package's own manifest, which is what the operator is admitting.
    pub manifest: String,
}

/// The words of the screen that takes a pasted offering.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Pasting {
    /// What is asked for.
    pub prompt: String,
    /// What stands in the empty field.
    pub hint: String,
    /// On the control that reads it.
    pub read: String,
}

/// The words of the screen that takes a pasted offering.
#[cfg_attr(feature = "ffi", uniffi::export(name = "offering_pasting"))]
pub fn pasting() -> Pasting {
    Pasting {
        prompt: "Paste a package offering. One begins `fueros://install`.".into(),
        hint: "fueros://install?v=1&…".into(),
        read: "Read it".into(),
    }
}

/// What is said where the kernel refused the link, with its reason.
#[cfg_attr(feature = "ffi", uniffi::export(name = "offering_unread"))]
pub fn unread(reason: String) -> String {
    format!("That is not a package offering this client reads.\n\n{reason}")
}

/// An offering as its screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Shown {
    /// What the person is told: the name as a claim, the image, the
    /// authority, the port and the whole of what the package declares.
    pub narration: String,
    /// Where no instance is known to install it on.
    pub nowhere: String,
    /// Above the field naming the instance.
    pub which: String,
    /// Above the authority, which is the operator's to change.
    pub authority_label: String,
    /// What the authority starts as.
    pub authority: String,
    /// Above the port.
    pub port_label: String,
    /// What the port starts as.
    pub port: String,
    /// What is said of the resource and its owner.
    pub minted: String,
    /// On the control that goes on to the install.
    pub install: String,
}

/// **What the person is shown of an offering**, before anything is filled.
#[cfg_attr(feature = "ffi", uniffi::export(name = "offering_shown"))]
pub fn shown(o: Offered) -> Shown {
    let port = o
        .port
        .map_or_else(|| "none suggested".to_string(), |p| p.to_string());
    Shown {
        narration: format!(
            "A package is offered for installation on a node you run.\n\n\
             Its distributor calls it:\n  {}\n\n\
             That name is their claim and nothing this client has checked.\n\n\
             image      {}\n\
             authority  {}\n\
             port       {port}\n\n\
             What the package declares it needs — this is what you would be admitting:\n\n{}",
            o.name,
            o.image,
            o.authority,
            o.manifest.trim_end(),
        ),
        nowhere: "You run no node this client knows of, so there is nowhere to install it. \
                  Launch or enroll one from the Operator screen first."
            .into(),
        which: "Which of your nodes".into(),
        authority_label: "The authority it answers under, which you can change".into(),
        authority: o.authority.clone(),
        port_label: "Where it listens on that machine's loopback (blank = auto)".into(),
        // Default to blank (auto-allocate free loopback port on the node) even
        // when the distributor suggests a port such as 7460, so installing a
        // second package never collides on an already-occupied port; the
        // distributor's suggestion stays visible in `narration` and the
        // operator can still override it explicitly.
        port: String::new(),
        minted: "The resource's identity is minted here and its owner is you. Nothing of either \
                 was in the link."
            .into(),
        install: "Install it".into(),
    }
}

/// **The fields the install is opened with**: the resource minted for it,
/// the owner, the authority and the port as the operator left them, and
/// the image, the manifest and the name as the offering gave them.
pub fn fields(o: &Offered, resource: &str, owner: &str, authority: &str, port: &str) -> Vec<Given> {
    vec![
        Given::of("resource", resource),
        Given::of("owner", owner),
        Given::of("authority", authority),
        Given::of("image", &o.image),
        Given::of("port", port),
        Given::of("manifest", &o.manifest),
        // the name members see it by, the distributor's until the operator
        // changes it on the act's screen
        Given::of("name", &o.name),
    ]
}

/// What going on to the install came to.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Enum))]
pub enum Going {
    /// It does not go on, and why, as the person is told.
    Refused {
        /// The words.
        words: String,
    },
    /// The install's screen is opened with these hints.
    Install {
        /// The act.
        act: String,
        /// Its hints, as a link's query carries them.
        query: String,
    },
}

/// **Go on to the install**: the act, pre-filled and not made. Every value
/// goes into a field on the act's own screen, where the person confirms it.
/// `owner` is the identity acting and `resource` the one minted for the
/// package, each nothing where the device could not supply it.
#[cfg_attr(feature = "ffi", uniffi::export(name = "offering_install"))]
pub fn install(
    o: Offered,
    at: String,
    owner: Option<String>,
    resource: Option<String>,
    authority: String,
    port: String,
) -> Going {
    let refused = |words: &str| Going::Refused {
        words: words.into(),
    };
    if at.is_empty() {
        return refused("name one of your nodes");
    }
    let Some(owner) = owner else {
        return refused("this device holds no identity, so there is no owner to install under");
    };
    let Some(resource) = resource else {
        return refused("this device could not mint an identity for the resource");
    };
    Going::Install {
        act: "install".into(),
        query: form(&fields(&o, &resource, &owner, &authority, &port)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(port: Option<u16>) -> Offered {
        Offered {
            name: "Shop".into(),
            image: "registry.example/shop:1".into(),
            authority: "shop.internal".into(),
            port,
            manifest: "roles = [\"reader\"]\n\n".into(),
        }
    }

    // functional: OPS-025
    #[test]
    fn an_offering_is_shown_as_a_claim_with_what_it_declares() {
        let s = shown(offered(Some(8080)));
        assert_eq!(
            s.narration,
            "A package is offered for installation on a node you run.\n\n\
             Its distributor calls it:\n  Shop\n\n\
             That name is their claim and nothing this client has checked.\n\n\
             image      registry.example/shop:1\n\
             authority  shop.internal\n\
             port       8080\n\n\
             What the package declares it needs — this is what you would be admitting:\n\n\
             roles = [\"reader\"]"
        );
        assert_eq!(s.authority, "shop.internal");
        assert_eq!(s.port, "");
        assert_eq!(s.install, "Install it");
        // an offering that suggests no port says so, and leaves the field
        // blank so the node auto-allocates a free loopback port
        let silent = shown(offered(None));
        assert!(silent.narration.contains("port       none suggested"));
        assert_eq!(silent.port, "");
        assert_eq!(
            unread("the link is for a newer client".into()),
            "That is not a package offering this client reads.\n\nthe link is for a newer client"
        );
        assert_eq!(pasting().read, "Read it");
    }

    // functional: OPS-025
    #[test]
    fn the_install_is_opened_filled_and_nothing_is_installed() {
        let going = install(
            offered(None),
            "10.0.0.1".into(),
            Some("aa".into()),
            Some("bb".into()),
            "desk.internal".into(),
            "7460".into(),
        );
        assert_eq!(
            going,
            Going::Install {
                act: "install".into(),
                query: "resource=bb&owner=aa&authority=desk.internal&\
                        image=registry.example%2Fshop%3A1&port=7460&\
                        manifest=roles%20%3D%20%5B%22reader%22%5D%0A%0A&name=Shop"
                    .into()
            }
        );
        // what the device could not supply stops it, each with its reason
        let stopped = |at: &str, owner: Option<&str>, resource: Option<&str>| match install(
            offered(None),
            at.into(),
            owner.map(str::to_owned),
            resource.map(str::to_owned),
            "a".into(),
            "1".into(),
        ) {
            Going::Refused { words } => words,
            Going::Install { .. } => panic!("it went on"),
        };
        assert_eq!(
            stopped("", Some("aa"), Some("bb")),
            "name one of your nodes"
        );
        assert_eq!(
            stopped("x", None, Some("bb")),
            "this device holds no identity, so there is no owner to install under"
        );
        assert_eq!(
            stopped("x", Some("aa"), None),
            "this device could not mint an identity for the resource"
        );
    }
}
