//! The command line's entry point.

use rhtn_cli::{diag, enrol, inspect, install, keys, launch, live, probe, resource};
use rhtn_codec::frame::Stream;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
usage: rhtn <command> [...]

  inspect [--kind <kind> | --frame control|request] [<file>]
        Decode bytes and print them. Hex or raw, from <file> or standard
        input. <kind> is the object's name in wire-format.md.

  keys mint <file>
        Write a new identity, readable by its owner alone. Refuses to
        replace one.
  keys show <file>
        Print an identity file's keyhash and key material.
  keys ssh <identity> [--private <file>]
        The node-control ssh key this identity derives: the authorized_keys
        line a launch installs on a machine, and with --private the private
        key written at 0600 for `ssh -i`. Derived from the signing seed, so
        the phrase that restores the identity restores the shell on the
        machines it launched (L §10).
  keys test <name>
        Print the test identity test-vectors/keys.md derives for <name>.
        These are not secret.

  node launch <identity> --provider <name> --credential-file <file>
        --region <slug> --size <slug> [--registry <host/path>] [--tag <tag>]
        [--credentials <n>] [--name <machine name>]
        Launch an instance at a hosting provider with the credential the
        file holds, wait for its address and its surface, then enrol it
        with a token minted here (L §10, OPS-020). The provider is one of:
        digitalocean, hetzner.
  node credential --provider <name> --credential-file <out>
        Open the provider's own token page, print the steps there, read
        the token pasted on standard input, try it at the provider, and
        write it to <out>, readable by its owner alone. No application is
        registered with any provider: the token is the operator's own,
        scoped and expiring as they chose. Providers: digitalocean, hetzner.
  node offers --provider <name> --credential-file <file>
        List the provider's regions and sizes.
  node destroy --provider <name> --credential-file <file> --id <machine id>
        Destroy a machine launched this way, at the provider.
  node enrol <identity> <surface> --token <64 hex> [...]
        Enrol an instance over its administration surface: fetch the
        transport key it minted, check the proof that it holds the token
        its configuration carried, and hand back a run signed over that
        key. Options:
          --credentials <n>   how many 48-hour credentials; default 7
          --endpoint <addr>   also sign an endpoint record naming <addr>
          --asn <n>           the provider's autonomous system, carried in
                              both records so concentration is observable
                              (D §3.4); `node launch` fills it itself
          --zone <label>      that provider's own name for the place, 1 to
                              32 bytes, beside the ASN and never without it
        `node renew` takes both too, and a re-signed anchor entry then
        carries the place beside each address it already named — which is
        how a node launched before the pair existed gains one, or a wrong
        one is corrected (I §4.4). The addresses themselves do not change.
        This is the provisioning page's work as an instrument: in a product
        the client does it (L §8.3). It crosses no protocol request.
  node renew <identity> <surface> [--credentials <n>]
        Sign the next run for an instance already enrolled, opening where
        its current run ends (I §7), and only over the transport key this
        identity has already signed for, which the instance shows; no
        token is needed. Neither record of §4.4 is re-signed.

  node install --at <surface> --identity <file> --resource <keyhash>
        --owner <keyhash> (--manifest <file> --image <ref> --authority <name>
        --port <n> | --offering <link>) [--name <text>]
        Install a package on an instance: the node writes its hosting
        entry, relays the manifest, and asks its host to pull and start
        the image (I §9.4). <identity> is the operator's, which the
        restricted ssh key is derived from. An option given beside
        --offering wins.
  node remove --at <surface> --identity <file> --resource <keyhash>
  node packages --at <surface>
        What the node installed: resource, container, image, port and
        authority.
  node running --at <surface> --identity <file>
  node logs --at <surface> --identity <file> --resource <keyhash>
        [--lines <n>]
        What the host runs, and one container's process output as its
        engine kept it (at most 500 lines).
  node log --at <surface> --resource <keyhash>
        What the instance wrote through its host's log binding (I §9.3),
        the last 64 KiB.
  node grant --at <surface> --resource <keyhash> --roles <a,b>
        [--of <clause> [--with <value>]] [--until <epoch seconds>]
        Grant roles the package declared (I §10.3). With no --of it is
        every member of the owner's horizon. Clauses: clients,
        grandclients, distance, most-trusted, top-fraction, joined-before,
        named.
  node grants --at <surface> --resource <keyhash>
        The grants in force, numbered. A number is this instrument's, read
        off the listing as it stands; the node is told the grant's own
        words, so a list that moved names nothing rather than another.
  node grant-narrow --at <surface> --resource <keyhash> --grant <n>
        --of <clause> [--with <value>]
        Add a clause to grant <n>, which is the and.
  node grant-drop --at <surface> --resource <keyhash> --grant <n>
        Withdraw grant <n>, ending the sessions it carried (I §10.5).
  node grant-template --at <surface> --resource <keyhash> --name <name>
        Take a grant the package offers, by its name.
  node relate --at <surface> --resource <keyhash>
        --relation <patron|subordinate|kin> [--group <name>]
        --instance <keyhash> [--address <host:port> --presents <64 hex>]
        Federate a package this node installed with another instance
        (I §9.2). --address and --presents are where another node hosts
        it: its federation listener and the key it presents.
  node unrelate --at <surface> --resource <keyhash>
        --relation <patron|subordinate|kin> [--group <name>]
        --instance <keyhash>
        Withdraw one, and the work it authorised with it.
  node acts --at <surface>
        The acts this instance declares it can be asked for.
  node offer --manifest <file> --name <name> --image <ref>
        --authority <name> [--port <n>]
        Compose the package offering a distributor publishes, as a link.
        <surface> is where the instance's administration surface is: the
        path of its socket, on the machine itself, or the machine's
        address, which is reached over its ssh with the key --identity
        derives (I §8.2).

  probe <identity> <node-keyhash> <address> <ask> [...]
        Attach and ask one read-only question. <ask> is one of:
          resolve <subject> <anchor> [<path-nibbles>]
          archive <subject> [<max>]
          catalog [<service-type>]
        --peer <keyhash>:<material> pins another identity; repeatable.

  resource <identity> <node-keyhash> <address> <resource-keyhash> [<path>]
        Ask a resource for something through the node hosting it (W §11.1),
        as a client of that host: the node evaluates this identity's reach
        as it evaluates any client's. **Not in `probe`**, which sends only
        what changes nothing; a resource request has an application effect.
        The operator's own check that what they installed answers.
          --post <media-type>  read a body from stdin and POST it instead
        --peer <keyhash>:<material> pins another identity; repeatable.

  diag merge <file>...
        Merge field-test diagnostic files (one JSON object a line, as a
        daemon's [log], rhtnp --log or a phone's bundle writes them) into
        one timeline by wall clock, and summarise: ceremony steps with
        durations, every refusal and abort, counts per layer and event.
  diag collect --listen <addr> --into <dir>
        Take the phones' live streams (field-test shell, plaintext TCP on
        the bench's own network) and append each to <dir>/<serial>.jsonl,
        the hello kept once per run; one line per connect and disconnect.
        Runs until killed. Lossy by design: the file pulled from the phone
        is the record.
  diag watch <dir>
        Follow every .jsonl under <dir> and print each ceremony step,
        refusal and abort as it is appended, with its source and ms.
        Runs until killed.

Nothing here sends a protocol request that changes state or spends a budget.
`node enrol` is out-of-band administration (I §8.2) and crosses none.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let r = match args.split_first() {
        Some((&"inspect", rest)) => do_inspect(rest),
        Some((&"keys", rest)) => do_keys(rest),
        Some((&"node", rest)) => do_node(rest),
        Some((&"probe", rest)) => do_probe(rest),
        Some((&"resource", rest)) => do_resource(rest),
        Some((&"diag", rest)) => match rest.split_first() {
            Some((&"merge", files)) => diag::merge_files(files),
            Some((&"collect", opts)) => {
                let mut args = opts.to_vec();
                let listen = flag(&mut args, "--listen");
                let into = flag(&mut args, "--into");
                match (listen, into, args.is_empty()) {
                    (Some(l), Some(d), true) => live::collect_main(l, d),
                    _ => Err("diag collect --listen <addr> --into <dir>".into()),
                }
            }
            Some((&"watch", [dir])) => live::watch_main(dir),
            _ => Err("diag merge <file>... | diag collect --listen <addr> --into <dir> | diag watch <dir>".into()),
        },
        _ => {
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("rhtn: {e}");
            ExitCode::FAILURE
        }
    }
}

/// One flag and its value, taken out of the arguments.
fn flag<'a>(args: &mut Vec<&'a str>, name: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| *a == name)?;
    if i + 1 >= args.len() {
        return None;
    }
    args.remove(i);
    Some(args.remove(i))
}

fn do_inspect(rest: &[&str]) -> Result<String, String> {
    let mut args: Vec<&str> = rest.to_vec();
    let kind = flag(&mut args, "--kind");
    let frame = flag(&mut args, "--frame");
    let raw = match args.first() {
        Some(path) => std::fs::read(path).map_err(|e| format!("{path}: {e}"))?,
        None => {
            use std::io::Read;
            let mut buf = Vec::new();
            std::io::stdin()
                .read_to_end(&mut buf)
                .map_err(|e| e.to_string())?;
            buf
        }
    };
    let bytes = inspect::read_blob(&raw);
    let what = match (kind, frame) {
        (Some(_), Some(_)) => {
            return Err("--kind and --frame say two different things about one blob".into());
        }
        (Some(k), None) => inspect::As::Kind(k),
        (None, Some("control")) => inspect::As::Frame(Stream::Control),
        (None, Some("request")) => inspect::As::Frame(Stream::Request),
        (None, Some(other)) => return Err(format!("--frame is control or request, not {other}")),
        (None, None) => inspect::As::Shape,
    };
    Ok(inspect::describe(&bytes, what, &known_identities()))
}

fn do_keys(rest: &[&str]) -> Result<String, String> {
    match rest {
        ["mint", path] => {
            let mut seeds = [[0u8; 32]; 2];
            for s in &mut seeds {
                *s = rhtn_transport::tls::random_bytes::<32>();
            }
            let id = keys::mint(&PathBuf::from(path), seeds)?;
            Ok(format!("written   {path}\n{}", keys::public_lines(&id)))
        }
        ["show", path] => keys::describe(&PathBuf::from(path)),
        // **the ssh key the identity derives** (`rhtn_crypto::ssh`): the
        // shell on the machines this identity launched, which the phrase
        // restores along with the identity
        ["ssh", path] => keys::host_control(&PathBuf::from(path), None, false),
        ["ssh", path, "--private", to] => {
            keys::host_control(&PathBuf::from(path), Some(&PathBuf::from(to)), false)
        }
        // **the second key, which is not a shell**: the restricted one an
        // install carries, which the host's `authorized_keys` binds to
        // `rhtn-package-runner` and nothing else
        ["ssh", path, "--runner"] => keys::host_control(&PathBuf::from(path), None, true),
        ["ssh", path, "--runner", "--private", to] => {
            keys::host_control(&PathBuf::from(path), Some(&PathBuf::from(to)), true)
        }
        ["test", name] => {
            let [ed, pq] = keys::test_seeds(name);
            let id = rhtn_crypto::SigningIdentity::from_seeds(&ed, &pq).public;
            Ok(format!(
                "{}seeds     {} {}\n",
                keys::public_lines(&id),
                inspect::hex(&ed),
                inspect::hex(&pq)
            ))
        }
        _ => Err("keys mint <file> | keys show <file> | keys ssh <file> [--runner] [--private <file>] | keys test <name>".into()),
    }
}

/// `node enrol`: the operator's side of an instance's administration
/// surface ([`enrol`]).
fn do_node(rest: &[&str]) -> Result<String, String> {
    match rest.first().copied() {
        Some("launch") => return do_launch(&rest[1..]),
        Some("offers") => return do_offers(&rest[1..]),
        Some("credential") => return do_credential(&rest[1..]),
        Some("destroy") => return do_destroy(&rest[1..]),
        // **the package manager an operator with no shell has**
        // (`infra-client-requirements.md` §9.4): the acts this node makes
        // on its own host, driven from here as the app drives them
        Some("acts") => return do_package(&rest[1..], Package::Acts),
        Some("offer") => return do_package(&rest[1..], Package::Offer),
        Some("install") => return do_package(&rest[1..], Package::Install),
        Some("remove") => return do_package(&rest[1..], Package::Remove),
        Some("grant") => return do_package(&rest[1..], Package::Grant),
        Some("grant-template") => return do_package(&rest[1..], Package::Template),
        Some("grants") => return do_package(&rest[1..], Package::Grants),
        Some("grant-narrow") => return do_package(&rest[1..], Package::Narrow),
        Some("grant-drop") => return do_package(&rest[1..], Package::Drop),
        Some("relate") => return do_package(&rest[1..], Package::Relate),
        Some("unrelate") => return do_package(&rest[1..], Package::Unrelate),
        Some("log") => return do_package(&rest[1..], Package::Log),
        Some("packages") => return do_package(&rest[1..], Package::Listed),
        Some("running") => return do_package(&rest[1..], Package::Running),
        Some("logs") => return do_package(&rest[1..], Package::Logs),
        _ => {}
    }
    let [sub, identity, at, opts @ ..] = rest else {
        return Err("node enrol|renew <identity> <surface> --token <64 hex> [...]".into());
    };
    if *sub != "enrol" && *sub != "renew" {
        return Err(format!(
            "`node {sub}` is not a command; there are `node launch`, `node offers`, \
             `node credential`, `node destroy`, `node enrol`, `node renew`, \
             `node acts`, `node offer`, `node install`, `node remove`, \
             `node grant`, `node grant-template`, `node grants`, `node grant-narrow`, \
             `node grant-drop`, `node relate`, `node unrelate`, `node packages`, \
             `node running`, `node logs` and `node log`"
        ));
    }
    let (mut token, mut credentials, mut endpoint) = (None, 7usize, None);
    // **where the machine is, where the operator knows it** [author,
    // 2026-11-06]: `node launch` fills both having chosen them, and a
    // machine enrolled by hand is in a place only its operator can say
    // (design §3.4, `light-client-requirements.md` §6)
    let (mut asn, mut zone): (Option<u64>, Option<String>) = (None, None);
    let mut i = 0;
    while i < opts.len() {
        let value = opts.get(i + 1).copied();
        let need = |what: &str| -> Result<&str, String> {
            value.ok_or_else(|| format!("--{what} takes a value"))
        };
        match opts[i] {
            "--token" => token = enrol::hex32(need("token")?),
            "--credentials" => {
                credentials = need("credentials")?
                    .parse()
                    .map_err(|_| "--credentials takes a count".to_string())?
            }
            "--endpoint" => {
                endpoint = Some(
                    need("endpoint")?
                        .parse()
                        .map_err(|_| "--endpoint takes an address and port".to_string())?,
                )
            }
            "--asn" => {
                asn = Some(
                    need("asn")?
                        .trim_start_matches("AS")
                        .parse()
                        .map_err(|_| "--asn takes an autonomous system number".to_string())?,
                )
            }
            "--zone" => {
                let z = need("zone")?;
                if z.is_empty() || z.len() > 32 {
                    return Err("--zone takes the provider's own label, 1 to 32 bytes".into());
                }
                zone = Some(z.to_string());
            }
            other => return Err(format!("{other} is not an option of `node {sub}`")),
        }
        i += 2;
    }
    // the zone rides beside the ASN and means nothing apart from it (§4.4)
    if zone.is_some() && asn.is_none() {
        return Err(
            "--zone needs --asn: a provider's own label for a place says where but not whose"
                .into(),
        );
    }
    // **an enrolment's alone**: a renewal signs only over a key this
    // identity has already signed for, which the instance shows
    if *sub == "enrol" && token.is_none() {
        return Err("--token is 64 hex digits, the one the configuration carries".into());
    }
    if credentials == 0 {
        return Err("a run of no credentials would enrol nothing".into());
    }
    let me = read_identity(identity)?;
    let ask = enrol::Ask {
        at: at.to_string(),
        token,
        credentials,
        endpoint,
        place: asn.map(|a| (a, zone)),
    };
    if *sub == "renew" {
        return enrol::renew(&me, &ask);
    }
    enrol::enrol(&me, &ask)
}

/// The `--name value` options of the launch commands, as a map.
fn options(
    opts: &[&str],
    allowed: &[&str],
) -> Result<std::collections::BTreeMap<String, String>, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut i = 0;
    while i < opts.len() {
        let key = opts[i]
            .strip_prefix("--")
            .ok_or_else(|| format!("{} is not an option", opts[i]))?;
        if !allowed.contains(&key) {
            return Err(format!("--{key} is not an option here"));
        }
        let value = opts
            .get(i + 1)
            .ok_or_else(|| format!("--{key} takes a value"))?;
        out.insert(key.to_string(), value.to_string());
        i += 2;
    }
    Ok(out)
}

/// `node launch <identity> --provider --credential-file --region --size [...]`.
fn do_launch(rest: &[&str]) -> Result<String, String> {
    let [identity, opts @ ..] = rest else {
        return Err("node launch <identity> --provider <name> --credential-file <file> --region <slug> --size <slug> [...]".into());
    };
    let o = options(
        opts,
        &[
            "provider",
            "credential-file",
            "region",
            "size",
            "registry",
            "tag",
            "credentials",
            "name",
        ],
    )?;
    let need = |k: &str| {
        o.get(k)
            .cloned()
            .ok_or_else(|| format!("--{k} is required"))
    };
    let me = read_identity(identity)?;
    let credentials: usize = o
        .get("credentials")
        .map(|c| {
            c.parse()
                .map_err(|_| "--credentials takes a count".to_string())
        })
        .transpose()?
        .unwrap_or(7);
    let ask = launch::Ask {
        provider: need("provider")?,
        credential: launch::credential_from(&need("credential-file")?)?,
        plan: launch::plan(
            &need("region")?,
            &need("size")?,
            o.get("registry").map(String::as_str),
            o.get("tag").map(String::as_str),
        ),
        name: o.get("name").cloned(),
        credentials,
    };
    launch::launch(&me, &ask)
}

/// `node credential --provider --credential-file`.
fn do_credential(opts: &[&str]) -> Result<String, String> {
    let o = options(opts, &["provider", "credential-file"])?;
    let need = |k: &str| {
        o.get(k)
            .cloned()
            .ok_or_else(|| format!("--{k} is required"))
    };
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    launch::credential(&need("provider")?, &need("credential-file")?, &mut input)
}

fn do_offers(opts: &[&str]) -> Result<String, String> {
    let o = options(opts, &["provider", "credential-file"])?;
    let need = |k: &str| {
        o.get(k)
            .cloned()
            .ok_or_else(|| format!("--{k} is required"))
    };
    launch::offers(
        &need("provider")?,
        &launch::credential_from(&need("credential-file")?)?,
    )
}

fn do_destroy(opts: &[&str]) -> Result<String, String> {
    let o = options(opts, &["provider", "credential-file", "id"])?;
    let need = |k: &str| {
        o.get(k)
            .cloned()
            .ok_or_else(|| format!("--{k} is required"))
    };
    launch::destroy(
        &need("provider")?,
        &launch::credential_from(&need("credential-file")?)?,
        &need("id")?,
    )
}

/// Which of the package acts `node <verb>` named.
enum Package {
    Acts,
    Offer,
    Install,
    Remove,
    Grant,
    Template,
    Grants,
    Narrow,
    Drop,
    Relate,
    Unrelate,
    Listed,
    Running,
    Logs,
    Log,
}

/// **`node install|remove|grant|grant-template|grants|grant-narrow|grant-drop|relate|unrelate|packages|running|logs|log`**:
/// the acts an operator
/// makes on the packages their own instance hosts ([`install`];
/// `infra-client-requirements.md` §9.4).
///
/// **`--at` is the surface's socket, or the machine it is on**
/// ([`rhtn_cli::surface`]): arriving on the socket is the authorisation,
/// and a machine is reached over its ssh with the key `--identity`
/// derives.
fn do_package(opts: &[&str], which: Package) -> Result<String, String> {
    let o = options(
        opts,
        &[
            "at",
            "identity",
            "resource",
            "owner",
            "authority",
            "image",
            "port",
            "manifest",
            "lines",
            "name",
            "offering",
            "roles",
            "of",
            "with",
            "until",
            "grant",
            "relation",
            "group",
            "instance",
            "address",
            "presents",
        ],
    )?;
    let number = |k: &str| -> Result<Option<u16>, String> {
        match o.get(k) {
            None => Ok(None),
            Some(v) => v
                .parse()
                .map(Some)
                .map_err(|_| format!("--{k} takes a number")),
        }
    };
    let ask = install::Ask {
        at: o.get("at").cloned().unwrap_or_default(),
        identity: o.get("identity").map(PathBuf::from),
        resource: o.get("resource").cloned(),
        owner: o.get("owner").cloned(),
        authority: o.get("authority").cloned(),
        image: o.get("image").cloned(),
        port: number("port")?,
        manifest: o.get("manifest").map(PathBuf::from),
        name: o.get("name").cloned(),
        lines: number("lines")?.map(usize::from),
        offering: o.get("offering").cloned(),
        roles: o.get("roles").cloned(),
        of: o.get("of").cloned(),
        with: o.get("with").cloned(),
        until: o.get("until").cloned(),
        relation: o.get("relation").cloned(),
        group: o.get("group").cloned(),
        instance: o.get("instance").cloned(),
        address: o.get("address").cloned(),
        presents: o.get("presents").cloned(),
        grant: match o.get("grant") {
            None => None,
            Some(v) => Some(
                v.parse()
                    .map_err(|_| "--grant takes the number `node grants` lists it under")?,
            ),
        },
    };
    match which {
        Package::Acts => install::acts(&ask),
        Package::Offer => install::offer(&ask),
        Package::Install => install::install(&ask),
        Package::Remove => install::remove(&ask),
        Package::Grant => install::grant(&ask),
        Package::Template => install::template(&ask),
        Package::Grants => install::grants(&ask),
        Package::Narrow => install::narrow(&ask),
        Package::Drop => install::drop_grant(&ask),
        Package::Relate => install::relate(&ask, true),
        Package::Unrelate => install::relate(&ask, false),
        Package::Listed => install::packages(&ask),
        Package::Running => install::running(&ask, false),
        Package::Logs => install::running(&ask, true),
        Package::Log => install::log(&ask),
    }
}

fn do_probe(rest: &[&str]) -> Result<String, String> {
    let mut args: Vec<&str> = rest.to_vec();
    let mut peers: Vec<rhtn_crypto::Identity> = Vec::new();
    while let Some(p) = flag(&mut args, "--peer") {
        let (_, material) = p.split_once(':').ok_or("--peer is <keyhash>:<material>")?;
        let bytes = hex_bytes(material).ok_or("--peer material is not hex")?;
        peers.push(
            rhtn_crypto::Identity::from_key_material(&bytes)
                .ok_or("--peer material is not a KeyMaterial array")?,
        );
    }
    let [identity, target, addr, rest @ ..] = args.as_slice() else {
        return Err("probe <identity> <node-keyhash> <address> <ask> [...]".into());
    };
    let ask = match rest {
        ["resolve", subject, anchor, path @ ..] => {
            let nibbles: Vec<u8> = path
                .first()
                .map(|p| p.bytes().map(|c| c - b'0').collect())
                .unwrap_or_default();
            let p = rhtn_node::resolution::Path::from_indices(&nibbles);
            probe::Ask::Resolve {
                subject: keyhash(subject)?,
                anchor: keyhash(anchor)?,
                path: p.bytes,
                nibbles: p.nibbles,
            }
        }
        ["archive", subject, max @ ..] => probe::Ask::Archive {
            subject: keyhash(subject)?,
            max_records: max.first().and_then(|m| m.parse().ok()).unwrap_or(16),
        },
        ["catalog", service @ ..] => probe::Ask::Catalog {
            service_type: service.first().map(|s| s.to_string()),
        },
        _ => return Err("the ask is resolve, archive or catalog".into()),
    };
    let target = keyhash(target)?;
    let addr: std::net::SocketAddr = addr
        .parse()
        .map_err(|_| format!("{addr} is not an address and port"))?;
    let me = read_identity(identity)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let (session, _ep) = probe::attached(me, &peers, target, addr).await?;
        probe::ask(&session, &ask, rhtn_transport::tls::random_bytes::<16>()).await
    })
}

/// **One request to a resource, which has an application effect**
/// (`crate::resource`): named apart from `probe` for that reason.
fn do_resource(rest: &[&str]) -> Result<String, String> {
    let mut args: Vec<&str> = rest.to_vec();
    let mut peers: Vec<rhtn_crypto::Identity> = Vec::new();
    while let Some(p) = flag(&mut args, "--peer") {
        let (_, material) = p.split_once(':').ok_or("--peer is <keyhash>:<material>")?;
        let bytes = hex_bytes(material).ok_or("--peer material is not hex")?;
        peers.push(
            rhtn_crypto::Identity::from_key_material(&bytes)
                .ok_or("--peer material is not a KeyMaterial array")?,
        );
    }
    let post = flag(&mut args, "--post");
    let [identity, target, addr, which, rest @ ..] = args.as_slice() else {
        return Err(
            "resource <identity> <node-keyhash> <address> <resource-keyhash> [<path>]".into(),
        );
    };
    let path = rest.first().copied().unwrap_or("/").to_string();
    let which = keyhash(which)?;
    let target = keyhash(target)?;
    let addr: std::net::SocketAddr = addr
        .parse()
        .map_err(|_| format!("{addr} is not an address and port"))?;
    // the body, where one was asked for: read whole from stdin, so a file
    // or a here-document reaches the resource unaltered
    let body = match post {
        None => None,
        Some(media) => {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::io::stdin()
                .read_to_end(&mut bytes)
                .map_err(|e| format!("reading the body from stdin: {e}"))?;
            Some((media, bytes))
        }
    };
    let me = read_identity(identity)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let (session, _ep) = probe::attached(me, &peers, target, addr).await?;
        resource::ask(
            &session,
            which,
            &path,
            body.as_ref().map(|(m, b)| (*m, b.clone())),
        )
        .await
    })
}

fn read_identity(path: &str) -> Result<rhtn_crypto::SigningIdentity, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() != keys::IDENTITY_BYTES {
        return Err(format!(
            "{path} is {} bytes, not {}",
            bytes.len(),
            keys::IDENTITY_BYTES
        ));
    }
    let (ed, pq): ([u8; 32], [u8; 32]) = (
        bytes[..32].try_into().unwrap(),
        bytes[32..].try_into().unwrap(),
    );
    Ok(rhtn_crypto::SigningIdentity::from_seeds(&ed, &pq))
}

fn keyhash(s: &str) -> Result<[u8; 32], String> {
    hex_bytes(s)
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| format!("{s} is not a 64-digit hex keyhash"))
}

fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

/// The identities this tool verifies against: those given with `--peer`
/// and no others.  It holds no key store, and says "unverifiable" rather
/// than guessing (`wire-format.md` §3.4).
fn known_identities() -> Vec<rhtn_crypto::Identity> {
    Vec::new()
}
