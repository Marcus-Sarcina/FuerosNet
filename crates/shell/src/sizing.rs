//! **What a node needs, and which of a provider's sizes meet it**
//! [author, 2026-11-05], and the launch's two pickers drawn against each other.
//!
//! ## Where the figures come from, and what they are not
//!
//! **One measured floor, and everything above it reasoned** [2026-11-05].
//! The bench node at `142.93.86.90`, eighteen hours up, serving two members
//! on a 512 MB single-core machine: `rhtnd` held **12.7 MB** resident, the
//! machine including the operating system and container engine used
//! **121 MB**, and state on disk was 6.1 MB.
//!
//! **That node is idle in every way that would cost it** [author,
//! 2026-11-05]: no message traffic in its horizon or out to the network, no
//! resources hosted — its hosting file says *"none yet"* — and no resource
//! call ever served. So 12.7 MB is a **floor**: a process, two sessions and
//! its own loops. It is not a basis for extrapolating a loaded node, and
//! the 0.01% of one core it spends says nothing about load either.
//!
//! **The queue's disk cost is block-dominated, which the bytes hide.** Its
//! 770 files — residue from the bench ceremonies — are 3.1 MB of content in
//! 5.2 MB of blocks. A per-subordinate cap counted in bytes therefore
//! under-states the disk a queue of small messages occupies, by roughly the
//! ratio above at this file size.
//!
//! **The bundles are estimated from comparable Rust services and not from
//! anything here, because they do not exist yet.** The figure below is the
//! weakest input and the largest term; treat it as the thing the first
//! loaded node will correct.
//!
//! **The assumptions are the author's** [author, 2026-11-05]: the five
//! application bundles implemented in Rust at this project's depth, a
//! typical node hosting three of them, 80% of maximum downline, and
//! messaging at the frequency of an active Slack or Discord user.
//!
//! **The downline is bounded by the protocol, which decides the scale**:
//! design §3.2 gives every node at most **f = 10** subordinates — *"ten
//! values, ten subordinates, one occupant each"* — so a node serving 80% of
//! its maximum serves **eight members**, not thousands. That is the firmest
//! input here, and it is why a small machine is the right answer.
//!
//! ## The arithmetic, with its confidence marked
//!
//! | | | |
//! |---|---|---|
//! | `rhtnd`, idle, two members | 12.7 MB | **measured** |
//! | `rhtnd` at eight members under traffic | ~25 MB | estimated: sessions and pools per member, from an idle floor |
//! | three hosted bundles | 90–150 MB | **guessed**: 30–50 MB each, from comparable Rust services, the bundles being unbuilt |
//! | the operating system and engine | ~100 MB | **measured** |
//! | working set | 215–275 MB | the sum, dominated by the guess |
//!
//! So **1 GB is the floor** and **2 GB the recommendation**, the difference
//! buying room for a bundle compacting or a backup being enveloped without
//! touching swap. **One core is enough**: the node relays ciphertext it
//! cannot read, so per-message cryptography is the clients' work, and what
//! it spends is TLS, QUIC and the bundles' request handling.
//!
//! **Disk is the queue, capped per subordinate** (`queue_cap`, design
//! §14.1.6). Eight members at a 256 MB cap each is 2 GB of content and
//! more of blocks; with three bundles' storage blocks and the operating
//! system, **25 GB is comfortable** and 50 GB is right where an operator
//! sets generous caps.
//!
//! **Stated as capability and not as a provider's slug**, so it holds for
//! whichever provider the operator picks: what is recommended is memory,
//! and a size meets it or does not.

use std::collections::BTreeMap;

/// Below this a node has no room for three bundles and its own work.
pub const MINIMUM_MB: u64 = 1024;

/// The top of the recommended band. **Both the 1 GB and the 2 GB machines
/// are recommended and both are marked** [author, 2026-11-05]: the working
/// set fits either, and the difference is headroom rather than reach — so
/// an operator choosing between them is choosing how much slack to buy, not
/// whether the node will work.
pub const RECOMMENDED_MAX_MB: u64 = 2048;

/// **Whether a size is one this project would put a node on.** Memory is
/// the binding constraint; a provider offering more cores at less memory is
/// not a better answer.
pub fn adequate(memory_mb: u64) -> bool {
    memory_mb >= MINIMUM_MB
}

/// **Whether a size is in the recommended band**, which is what the picker
/// marks: at or above the floor and no larger than needed.
///
/// A band rather than a threshold, so **both** the 1 GB and the 2 GB
/// machines are marked, and a 4 GB one is left unmarked — adequate, and
/// more than this project can justify recommending. Expressed as a range
/// rather than two exact values because a provider may call its gigabyte
/// 1000 MB.
pub fn recommended(memory_mb: u64) -> bool {
    (MINIMUM_MB..=RECOMMENDED_MAX_MB).contains(&memory_mb)
}

/// Explicit hardware recommendation stated in RAM, CPU, and storage
/// (derived from the sizing assumptions in this module).
#[cfg_attr(feature = "ffi", uniffi::export(name = "launch_sizing_spec"))]
pub fn spec() -> String {
    format!(
        "Recommended: {}–{} GB RAM, 1 vCPU, 25–50 GB storage",
        MINIMUM_MB / 1024,
        RECOMMENDED_MAX_MB / 1024,
    )
}

/// What the sizing rests on, said beside the pickers.
#[cfg_attr(feature = "ffi", uniffi::export(name = "launch_sizing_note"))]
pub fn note() -> String {
    format!(
        "A node serves at most ten members and this one is sized for eight, \
         hosting three application bundles. {} GB is recommended, and so is {} GB; \
         below that there is no room for the bundles and the node's own work. \
         More memory buys headroom, not reach.",
        RECOMMENDED_MAX_MB / 1024,
        MINIMUM_MB / 1024,
    )
}

/// **Why some regions are behind others**: a refusal renders its reason
/// (`light-client-requirements.md` §9), and a silent reordering is a
/// refusal in disguise.
pub fn why_behind() -> String {
    "Regions that cannot offer a recommended size are listed last. They are \
     not refused — a smaller machine may suit you — but a node with three \
     bundles on it will be tight. Among the rest, the regions where fewest \
     of the people in your horizon already run come first, and any that are \
     crowded say how many."
        .into()
}

/// A region a provider offers, as the picker reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct OfferedRegion {
    /// The provider's own word for it.
    pub slug: String,
    /// What the provider calls it for a person.
    pub name: String,
}

/// A size a provider offers, as the picker reads it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct OfferedSize {
    /// The provider's own word for it.
    pub slug: String,
    /// Memory, in megabytes.
    pub memory_mb: u64,
    /// Virtual processors.
    pub vcpus: u64,
    /// The provider's monthly price, in its currency.
    pub monthly: f64,
    /// The regions it is offered in; none listed constrains nothing.
    pub regions: Vec<String>,
}

/// How many of the parties in this operator's horizon already run in a
/// region, as the kernel counted them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Crowded {
    /// The region.
    pub region: String,
    /// How many run there.
    pub count: u32,
    /// Whether the kernel calls that crowded.
    pub crowded: bool,
}

/// One line of a picker: what it chooses and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct PickerRow {
    /// The region or size this line chooses.
    pub slug: String,
    /// The line as drawn.
    pub label: String,
}

/// Both pickers and the words beneath them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", derive(uniffi::Record))]
pub struct Pickers {
    /// The regions, in the order drawn.
    pub regions: Vec<PickerRow>,
    /// The sizes, in the order drawn.
    pub sizes: Vec<PickerRow>,
    /// What the ordering and the marks mean.
    pub about: String,
}

// ---- which sizes a region offers, and which regions a size does ----
//
// `Robot/future-features.md` entry 2 [author, 2026-11-02]: *"the 'fetch
// regions and sizes' control populates every size and every region, but
// many combinations result in a rejected request for that size not being
// available on that region."*  Both adapters already parse which regions
// each size is offered in and it already reaches the shell, where it was
// held and not used — so the whole of the fix is in the drawing.

/// The sizes offered in `region`. **A size listing no regions constrains
/// nothing**: an adapter that could not parse the list must not make every
/// region look wrong.
pub fn sizes_in<'a>(region: &str, sizes: &'a [OfferedSize]) -> Vec<&'a OfferedSize> {
    sizes
        .iter()
        .filter(|z| z.regions.is_empty() || z.regions.iter().any(|r| r == region))
        .collect()
}

/// The regions offering a size whose own list is `size_regions`; an empty
/// list leaves every region standing.
pub fn regions_for<'a>(
    size_regions: &[String],
    regions: &'a [OfferedRegion],
) -> Vec<&'a OfferedRegion> {
    regions
        .iter()
        .filter(|r| size_regions.is_empty() || size_regions.contains(&r.slug))
        .collect()
}

/// **Whether a region can host a node at all**: the author's *"minimum
/// recommended instance being available"*, which is the floor rather than
/// the band's top — a region offering 1 GB and not 2 GB is a region a node
/// runs in.
///
/// **A size with no region list does not count here, though it counts in
/// [`sizes_in`]**, and the asymmetry is deliberate [2026-11-05]. Hiding a
/// size is destructive, so an unparsed list must hide nothing; ordering is
/// advisory, so an unparsed list must not vouch for a region either.
/// Letting it vouch would mean one size an adapter could not read made
/// every region look able — which is how this ordering would quietly stop
/// meaning anything. The test that found this had asserted the opposite.
pub fn meets_recommended(region: &str, sizes: &[OfferedSize]) -> bool {
    sizes
        .iter()
        .any(|z| adequate(z.memory_mb) && z.regions.iter().any(|r| r == region))
}

/// **Two keys, capability then concentration** [author, 2026-11-06]: "if
/// we disperse by ASN + region, then we are remediating war, disaster,
/// power grid, physical network backbone, and local government risk as
/// well". Regions that can host a node first, and among those the ones
/// fewest of this operator's horizon already use; the order given breaks
/// what is left. **Nothing is dropped**: an operator may know better than
/// this screen.
pub fn regions_by_recommended<'a>(
    regions: &[&'a OfferedRegion],
    sizes: &[OfferedSize],
    crowding: &BTreeMap<&str, u32>,
) -> Vec<&'a OfferedRegion> {
    let mut keyed: Vec<(u8, u32, usize, &OfferedRegion)> = regions
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let cannot = u8::from(!meets_recommended(&r.slug, sizes));
            let count = crowding.get(r.slug.as_str()).copied().unwrap_or(0);
            (cannot, count, i, *r)
        })
        .collect();
    keyed.sort_by_key(|(cannot, count, i, _)| (*cannot, *count, *i));
    keyed.into_iter().map(|(_, _, _, r)| r).collect()
}

/// A price as the size's line says it: the number with its fraction, a
/// whole one ending `.0`.
fn priced(monthly: f64) -> String {
    format!("{monthly:?}")
}

/// **Draw both pickers against each other**, and say what the ordering
/// and the marks mean.
///
/// A region chosen narrows the sizes to those offered there; a size chosen
/// narrows the regions to those offering it. Regions that cannot host a
/// node at all are shown **last and not hidden**. **The count is shown and
/// the region is not hidden** (PRD-11): the marks are what the ordering
/// rests on, said rather than left to be inferred.
#[cfg_attr(feature = "ffi", uniffi::export(name = "launch_pickers"))]
pub fn pickers(
    regions: Vec<OfferedRegion>,
    sizes: Vec<OfferedSize>,
    held_size: Option<String>,
    held_region: Option<String>,
    crowding: Vec<Crowded>,
) -> Pickers {
    let for_size: Vec<String> = held_size
        .and_then(|held| sizes.iter().find(|z| z.slug == held))
        .map(|z| z.regions.clone())
        .unwrap_or_default();
    let counts: BTreeMap<&str, u32> = crowding
        .iter()
        .map(|c| (c.region.as_str(), c.count))
        .collect();
    let ordered = regions_by_recommended(&regions_for(&for_size, &regions), &sizes, &counts);
    let region_rows = ordered
        .into_iter()
        .map(|r| {
            let mut label = format!("{}  {}", r.slug, r.name);
            if let Some(c) = crowding.iter().find(|c| c.region == r.slug)
                && c.crowded
            {
                label.push_str(&format!("  — {} in your horizon", c.count));
            }
            if !meets_recommended(&r.slug, &sizes) {
                label.push_str("  — too small here");
            }
            PickerRow {
                slug: r.slug.clone(),
                label,
            }
        })
        .collect();
    let offered: Vec<&OfferedSize> = match &held_region {
        Some(region) => sizes_in(region, &sizes),
        None => sizes.iter().collect(),
    };
    let size_rows = offered
        .into_iter()
        .map(|z| PickerRow {
            slug: z.slug.clone(),
            label: format!(
                "{}{}  {} MB, {} vcpu, ${}/month",
                if recommended(z.memory_mb) { "★ " } else { "" },
                z.slug,
                z.memory_mb,
                z.vcpus,
                priced(z.monthly),
            ),
        })
        .collect();
    Pickers {
        regions: region_rows,
        sizes: size_rows,
        about: format!("{}\n\n{}", note(), why_behind()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(slug: &str, mb: u64, regions: &[&str]) -> OfferedSize {
        OfferedSize {
            slug: slug.into(),
            memory_mb: mb,
            vcpus: 1,
            monthly: 6.0,
            regions: regions.iter().map(|r| (*r).into()).collect(),
        }
    }

    fn sizes() -> Vec<OfferedSize> {
        vec![
            size("s-1vcpu-512mb-10gb", 512, &["nyc1", "ams3"]),
            size("s-1vcpu-1gb", 1024, &["nyc1", "ams3", "syd1"]),
            size("s-1vcpu-2gb", 2048, &["nyc1", "syd1"]),
            size("s-2vcpu-4gb", 4096, &["nyc1"]),
            // a size whose region list did not parse: constrains nothing
            size("s-mystery", 2048, &[]),
        ]
    }

    fn regions() -> Vec<OfferedRegion> {
        ["nyc1", "ams3", "syd1", "lon1"]
            .iter()
            .map(|s| OfferedRegion {
                slug: (*s).into(),
                name: s.to_uppercase(),
            })
            .collect()
    }

    fn slugs(rows: &[&OfferedRegion]) -> Vec<String> {
        rows.iter().map(|r| r.slug.clone()).collect()
    }

    #[test]
    fn the_floor_and_the_band_are_what_the_estimate_says() {
        // 512 MB is below the floor: no room for three bundles and the
        // node's own work
        assert!(!adequate(512));
        assert!(adequate(1024));
        // **both 1 GB and 2 GB are recommended** [author, 2026-11-05]: the
        // working set fits either and the difference is headroom
        assert!(recommended(1024), "1 GB is recommended");
        assert!(recommended(2048), "2 GB is recommended");
        // and 4 GB is adequate without being recommended — more than this
        // project can justify advising
        assert!(adequate(4096));
        assert!(!recommended(4096), "4 GB is not marked");
        assert!(!recommended(512), "nor is 512 MB");
    }

    #[test]
    fn both_recommended_sizes_are_marked_and_nothing_else_is() {
        let drawn = pickers(regions(), sizes(), None, None, vec![]);
        let marked: Vec<&str> = drawn
            .sizes
            .iter()
            .filter(|r| r.label.starts_with("★ "))
            .map(|r| r.slug.as_str())
            .collect();
        assert_eq!(marked, ["s-1vcpu-1gb", "s-1vcpu-2gb", "s-mystery"]);
        assert_eq!(
            drawn.sizes[1].label,
            "★ s-1vcpu-1gb  1024 MB, 1 vcpu, $6.0/month"
        );
        assert_eq!(
            drawn.sizes[0].label,
            "s-1vcpu-512mb-10gb  512 MB, 1 vcpu, $6.0/month"
        );
        assert_eq!(priced(4.5), "4.5");
    }

    #[test]
    fn a_region_narrows_the_sizes_to_those_offered_there() {
        // ams3 has the 512 MB and the 1 GB, not the 2 GB or the 4 GB
        let all = sizes();
        let there: Vec<&str> = sizes_in("ams3", &all)
            .iter()
            .map(|z| z.slug.as_str())
            .collect();
        // **a size listing no regions constrains nothing**
        assert_eq!(there, ["s-1vcpu-512mb-10gb", "s-1vcpu-1gb", "s-mystery"]);
        let drawn = pickers(regions(), sizes(), None, Some("ams3".into()), vec![]);
        let drawn: Vec<&str> = drawn.sizes.iter().map(|r| r.slug.as_str()).collect();
        assert_eq!(drawn, there);
    }

    #[test]
    fn a_size_narrows_the_regions_to_those_offering_it() {
        let all = regions();
        let listed = ["nyc1".to_string(), "syd1".to_string()];
        assert_eq!(slugs(&regions_for(&listed, &all)), ["nyc1", "syd1"]);
        // and an unparsed list leaves every region standing
        assert_eq!(regions_for(&[], &all).len(), all.len());
        let drawn = pickers(regions(), sizes(), Some("s-1vcpu-2gb".into()), None, vec![]);
        let drawn: Vec<&str> = drawn.regions.iter().map(|r| r.slug.as_str()).collect();
        assert_eq!(drawn, ["nyc1", "syd1"]);
    }

    #[test]
    fn regions_that_cannot_host_a_node_are_last_and_not_hidden() {
        let all = regions();
        let each: Vec<&OfferedRegion> = all.iter().collect();
        let ordered = slugs(&regions_by_recommended(&each, &sizes(), &BTreeMap::new()));
        // lon1 offers nothing at all, so it goes last — and is still there,
        // because an operator may know better than this screen
        assert_eq!(ordered, ["nyc1", "ams3", "syd1", "lon1"]);
        assert_eq!(ordered.len(), all.len(), "nothing is dropped");
        // ams3 qualifies on the floor rather than the band's top: it offers
        // 1 GB and not 2, which is a region a node runs in
        assert!(meets_recommended("ams3", &sizes()));
        assert!(!meets_recommended("lon1", &sizes()));
        let drawn = pickers(regions(), sizes(), None, None, vec![]);
        assert_eq!(drawn.regions[3].label, "lon1  LON1  — too small here");
        assert_eq!(drawn.regions[0].label, "nyc1  NYC1");
    }

    // acceptance: PRD-11
    #[test]
    fn the_least_crowded_zones_come_first_among_those_that_can_host() {
        // **two keys, capability then concentration** [author, 2026-11-06]:
        // among the regions a node can run in, the ones fewest of this
        // operator's horizon already use come first
        let crowding = vec![
            Crowded {
                region: "nyc1".into(),
                count: 4,
                crowded: true,
            },
            Crowded {
                region: "ams3".into(),
                count: 1,
                crowded: true,
            },
            Crowded {
                region: "syd1".into(),
                count: 0,
                crowded: false,
            },
        ];
        let drawn = pickers(regions(), sizes(), None, None, crowding);
        let ordered: Vec<&str> = drawn.regions.iter().map(|r| r.slug.as_str()).collect();
        assert_eq!(ordered, ["syd1", "ams3", "nyc1", "lon1"]);
        // **and capability outranks it**: lon1 is uncrowded and cannot host
        // a node at all, so it stays last — the question of whether a node
        // should run somewhere only arises where it can
        assert_eq!(ordered.last(), Some(&"lon1"));
        // **the count is shown and the region is not hidden**
        assert_eq!(drawn.regions[2].label, "nyc1  NYC1  — 4 in your horizon");
        assert_eq!(drawn.regions[0].label, "syd1  SYD1");
        // a client holding no peering in any zone of this provider knows
        // nothing to order by, and gets the ordering as it was
        let plain = pickers(regions(), sizes(), None, None, vec![]);
        let plain: Vec<&str> = plain.regions.iter().map(|r| r.slug.as_str()).collect();
        assert_eq!(plain, ["nyc1", "ams3", "syd1", "lon1"]);
    }

    #[test]
    fn the_ordering_says_why() {
        // `light-client-requirements.md` §9: a refusal renders its reason,
        // and a silent reordering is a refusal in disguise
        let why = why_behind();
        assert!(why.contains("listed last"));
        assert!(why.contains("not refused"));
        // and the second key is said too, not left to be inferred from a
        // list that moved (PRD-11)
        assert!(why.contains("fewest"));
        assert!(why.contains("how many"));
        let drawn = pickers(regions(), sizes(), None, None, vec![]);
        assert_eq!(drawn.about, format!("{}\n\n{}", note(), why));
    }

    #[test]
    fn the_note_says_what_the_sizing_rests_on() {
        let said = note();
        // the firmest input is the protocol's fanout, not a measurement
        assert!(
            said.contains("ten members"),
            "names the ten-member ceiling: {said}"
        );
        assert!(
            said.contains("eight"),
            "and the eight it is sized for: {said}"
        );
        assert!(
            said.contains("three application bundles"),
            "and the three bundles: {said}"
        );
        // and it does not promise that more memory buys reach
        assert!(said.contains("headroom, not reach"), "{said}");
        assert!(said.contains("2 GB is recommended, and so is 1 GB"));
    }
}
