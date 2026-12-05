# UI Pass Specification (2026-12-02)

Running screen-by-screen specification from the author's UI pass. Verbatim copy
given by the author is marked `[author, 2026-12-02]` and carried into the shell
with `// AUTHOR COPY [author, 2026-12-02]` (and shared copy into `rhtn-shell`
where both Android and Desktop use it).

---

## Screen 1 — First Run (`FirstRunActivity.kt`)

### 1A. Choice (`choice()`)

- **Title:** `Fueros`
- **Body copy (first identity)** `[author, 2026-12-02]`:
  > This device has no identity yet. Start a new one, or restore one from a stored seed phrase.
- **Body copy (adding another identity)** `[author, 2026-12-02]`:
  > Add another identity to this device.
  > Create a new identity, or restore one from a stored seed phrase.
  > Identities and data already on this device will remain.
- **Controls:**
  - Button: `Start a new identity`
  - Button: `Restore from a seed phrase`
- **Graphic:** FuerosNet crown (`/home/aspiringsavage/Pictures/FNCrown.png`, bundled into app assets/drawables), placed **below the controls**, centred vertically and horizontally in the remaining space, scaled to **3/4 screen width** (preserving aspect ratio).

### 1B. New Identity / Seed Phrase (`create()` → `shown(material, phrase)`)

- **Loading state:** Title `Your identity`, copy `Bringing the kernel up on it…` (unchanged unless revised).
- **Title** `[author, 2026-12-02]`: `Your identity: <id-hash>` (formatted identically to how an unaliased identity appears in the client).
- **Heading:** `Your seed phrase`
- **Copy:** *"Write these 24 words down, in order, and keep them apart from this device. They are the whole of your identity: anyone holding them is you, and nothing can show them again."*
- **Seed phrase widget:** 24 numbered words, 3 per line (set `FLAG_SECURE` in `releasable` builds while visible).
- **Button (moved directly below the seed phrase)** `[author, 2026-12-02]`: `I have written them down`
- **Heading:** `Public key material`
- **Removed copy** `[author, 2026-12-02]`: remove *"What a node is told about you. The bench reads it from here."*
- **Public key material widget** `[author, 2026-12-02]`: expandable text box showing the first few lines followed by an ellipsis (`…`); activating/tapping the box expands it to show the full 4,006-char raw key (and collapses on re-tap). *(Using `maxLines` + `TruncateAt.END` over the full string keeps `uiautomator` bench capture working automatically too.)*

### 1C. Restore from Phrase (`restore()` → `shown(material, null)`)

**Step 1 — Enter Seed Phrase (`restore()`):**
- **Title:** `Restore`
- **Copy** `[author, 2026-12-02]`: *"The 24 words, in order."*
- **Input:** `MultiAutoCompleteTextView` (`word word word …`, 4 lines, space-separated BIP-39 autocomplete).
- **Word count / status slot** `[author, 2026-12-02]`: live word count below the entry box in the same slot where the `warn`-coloured error/warning/status (`"bringing the kernel up on it…"` or refusal) appears.
- **Buttons:** `Restore` (disabled while kernel starts), `Back`.

**Step 2 — Restored + Backup Import (`shown(material, null)`):**
- **Title** `[author, 2026-12-02]`: `Your restored identity: <id-hash>`
- **Heading** `[author, 2026-12-02]`: `Records`
- **Copy** `[author, 2026-12-02]`: *"Your identity is now active on this device but your transaction history and other data must be recovered from other sources, such as a backup file."*
- **On return from system file picker with a selected backup file** `[author, 2026-12-02]`:
  - Show `AUTHOR COPY` (`PRD-09`): *"The archive you are restoring is complete only for the period of time covered and does not preclude the existence of additional transactions not recorded here."*
  - Show status line (`"opening it…"`, `Backup.imported(records, discarded)`, or refusal).
- **Buttons:** `Open a backup file`, `Continue`.
- **Below the actions:** Heading `Public key material` (no bench line) + same **1B** expandable text box (first few lines + ellipsis, expands on tap).

### 1D. Your Name (`name()`)

- **Title:** `Your name`
- **Copy** `[author, 2026-12-02]`: `Your FuerosNet Identity: <id-hash>` *(replaces the repeated 4,006-char Public key material block)*.
- **Heading** `[author, 2026-12-02]`: `Choose a display name`
- **Copy** `[author, 2026-12-02]`: *"This can be changed later in User Options."*
- **Input:** Single-line `EditText` (hint `a name`); **pre-filled with the restored default alias** when arriving from a restore whose backup carried one `[author, 2026-12-02]`.
- **Status/error line:** `warn`-coloured (`"keeping it…"` or refusal).
- **Button:** `Continue`

---

## Global Design Requirements

### G1. Colour Coding & Palettes `[author, 2026-12-02]`

- Rework colour coding around professionally designed palettes with **at least 24 distinct hues** each, defined centrally in `crates/brand/tokens.toml` (generated for Android, Desktop, and future iOS, contrast-checked by `crates/brand/generate.py`).
- Ship a minimum of **two selectable palettes**:
  1. **Standard** (≥24 distinct hues)
  2. **Colourblind-friendly** (≥24 distinct hues, CVD-safe)
- **Palette selector** lives in **User Options** and applies **globally**.
- Each hue in every palette has **two variants**:
  - **Full-chroma** → used for the user's own **Identity** colour codes (orbs, foot bar, card borders, `Msg.` orb outline).
  - **Muted** → used for colour codes assigned to **contacts**.

---

## Screen 2 — Shell (`ShellActivity.kt`)

### 2A. Persistent Chrome (Left Rail, Bottom Foot Bar, Scanner Orb) `[author, 2026-12-02]`

- **Left Rail:**
  - **Direct Messages orb:** text `"Msg."` (exact capitalisation and period), with a **narrow outline in the active identity's colour** (showing which identity new DMs will open as), plus unseen DM count badge.
  - **Meet orb:** remove `"◎"`. Retains the same size and circular outline as the other rail orbs, with the **Rubin's vase** defined by subtracting two facing human profiles (negative space) from that same circular outline, filled in the focused identity's colour.
  - **Divider:** horizontal rule separating global actions from subnet orbs.
  - **Subnet orbs:** all identities' subnets together, coloured in owning identity's full-chroma colour, with crowns and unseen badges.
  - **Second-patron indicator orb (`PRD-04`):** when the focused identity has exactly one patron, show a **second Subnet Orb directly beneath its active subnet orb** displaying a **yellow `!`**. Tapping it opens a pop-up dialog with `AUTHOR COPY` (`PRD-04`):
    > You are currently connected to FuerosNet through a single patron. This means that your reachability and view of the network flow through a single person and his infrastructure. Consider a second adoption to strengthen your connection to the network as a whole.
- **Bottom Foot Bar & QR Scanner Orb:**
  - Left: **User Options** button (focused identity colour; tap → User Options, long-press → Identity Switcher).
  - Middle: **Identity nameplate / Home** pill (focused identity colour; tap → Home, long-press → Identity Switcher).
  - Right: **Multi-purpose QR scanner orb** — slightly larger orb at the **bottom-right of the screen**, anchored on and rising above the same baseline as User Options and the Identity Picker; tap → opens `ScanActivity` as focused identity.

### 2B. Home Content (`Chrome.Place.Home`) `[author, 2026-12-02]`

- **Unified activity feed:** most-recent-first feed of messages and notifications from **all DMs and all subnets** (DM threads/messages, subnet board posts, pending relocations, waiting resource asks), each rendered in the **framed card format used in DMs** (border coloured by the owning identity's full-chroma colour).
- **Backup button (pinned to the bottom of the content frame; no surrounding copy on Home):**
  - Before any backup is taken: label `"Make a Backup"`.
  - After a backup is taken: **hidden for 7 days** (persist last backup timestamp).
  - After 7 days have elapsed: re-displays with label `"Refresh your Backup"`.
  - *(Note: `PRD-07` backup explanation stays on `BackupActivity`.)*

### 2C. Subnet View (`Chrome.Place.Subnet`) `[author, 2026-12-02]`

- **Header bar (tappable → opens 2D Subnet Options):**
  - Title: `<patron's alias>'s <subnet alias>` (or `subnet <8-hex>…` if unnamed; when the user is the subnet's root with no patron, `<subnet alias>` / `subnet <8-hex>…`).
  - Add a clear visual affordance indicating it is clickable and opens Subnet Options (e.g. trailing chevron `›` / gear glyph).
- **Resource launchers:**
  - Keep existing card styling (`sunken` fill, `1 dp` `rule` border, `10 dp` corners, icon or 2-letter mark, bold name, unseen waiting badge).
  - Arrange in a **2-column grid**, **up to 3 rows deep** (up to 6 visible without scrolling).
  - At 3 rows of launchers, the launcher section occupies **~40% of the vertical extent of the content area** (when fewer than 3 rows, size naturally to fit the rows present).
  - If there are **more than 6 resources** on a node, the launcher block itself becomes **vertically scrollable**, with **vertical edge fading** (`isVerticalFadingEdgeEnabled = true` / saturation fade hint) indicating the direction(s) of scrollability.
- **Section divider:**
  - Below the launchers, a **centred thin horizontal line** spanning **80% of the width of the content area**, coloured to match the **gold of the FN crown logo** (`fn_crown.png`).
- **Board section:**
  - **No `"Board"` heading.**
  - **Action row (`[author, 2026-12-03]`):** styled like a launcher card above (`sunken` fill, `1 dp` `rule` border, `10 dp` corners), **shorter height** (single line plus compact padding), **remove the square `+` button device** and replace with a **bold colour-coded right carat (`>`)** in the owning identity's colour at the **same font size as the button text**, label **`New thread`**, **no subtitle**; tap → opens `BoardActivity` (compose new thread).
  - **Thread list:** keep existing row format (`<thread title>` or `"A thread begun out of your reach"` + ` (<N> unread)` when unread > 0; subtitle `began by <alias>, <N> post(s), <time> ago`; muted `"Nothing posted yet that reaches you here."` when empty); tap → opens `BoardActivity` on that thread.
- **Blocking overlay (node moved):**
  - Unchanged: non-cancelable `AlertDialog` with relocation question and `Accept` / `Do not connect` buttons.

### 2D. Subnet Options (`Chrome.Place.SubnetOptions`) `[author, 2026-12-02; refined 2026-12-03]`

- **Header bar:** `‹` back arrow + subnet name.
- **Avatar & Alias (`[author, 2026-12-03]`):**
  - Heading: **`Your avatar in <subnet alias>`** (replaces `"Your profile here"`).
  - Avatar preview image: **double diameter (`104 dp`)**, beside picture picker (`Choose picture` / `Change picture` + `Clear`, square-cropped JPEG ≤ 64 KiB published via `publish_profile` kind 0).
  - Alias row: **`Your alias in <subnet alias>`** (replaces `"Your alias here"`), publishes `KIND_OWN` profile preserving any chosen picture.
- **Section — `Authority` (`[author, 2026-12-03]`, replaces `"Authority & key"`):**
  - **Patronage block:**
    - Label `[author, 2026-12-03]`: `You are a client of <patron's alias> in <subnet alias> since <date of adoption 'Mon dd, yyyy'>`
    - No subtitle; single-row button: **`Leave this subnet`** → opens `LeavingActivity`.
  - **Key rotation block:**
    - Label `[author, 2026-12-03]`: `Rotate the ID you use in <subnet alias>`
    - Subtitle `[author, 2026-12-03]`: `Meet with <patron's alias> to be re-adopted under a different ID. Your data and connections will be preserved.`
    - Single-row button: **`Meet with <patron's alias>`**
    - Tap → opens selection menu of existing held identities (excluding the current identity for this subnet) plus `Create a new identity`.
    - If a new identity is selected, hold the key material / seed phrase page until **after a successful rotation meeting**.
    - For all selections, display the QR proposing the rotation transaction directly in `MeetActivity` with title `[author, 2026-12-03]`:
      > Have `<patron's alias>` scan to begin a rotation meeting.
      > ONLY `<patron's alias>` can perform an identity rotation for you in `<subnet alias>`.
- **Members & downline:**
  - Downline summary (`Shell.downline`) plus structured member list for this subnet (direct downline, upline/patrons, and known horizon members with avatars, standing offsets, and tap-to-DM / long-press options).
- **Root-only block:** rename subnet (`publish_profile` kind 1).
- **Operator-only row:** `Your node here` → `OperatorActivity`.

### 2E. User Options (`Chrome.Place.Options`) `[author, 2026-12-03]`

- **Pinned header bar (global options/sub-page convention):**
  - Pinned to the top of the screen so it never scrolls with content.
  - Background colour matches the left gutter (`Palette.RAIL`) with `Palette.RAIL_INK` `‹` back arrow + title (`User Options` on 2E).
  - Carried over to all options & sub-pages (`2D Subnet Options`, `OperatorActivity`, `AttachActivity`, `BackupActivity`, `PairingActivity`, `DesktopActivity`, `LeavingActivity`, `RotationActivity`, `WipeActivity`, `OfferingActivity`, `NodePageActivity`).
- **Display name for the current active identity:**
  - Subtitle: `<default alias>` (or `Not set`); tap → `AlertDialog` titled `Display name` with single-line `EditText` (hint `a name`), `Save` / `Cancel`.
- **Color palette:**
  - Subtitle `[author, 2026-12-03]`: *"This color indicates subnets, chats, and actions which will be taken as `<active user alias>` as opposed to any others you may be using on this device."*
  - Inline radio buttons: `Standard`, `Colorblind-friendly`.
- **Color:**
  - Subtitle: `<active color name>`.
  - Inline **6×4 swatch grid** showing all 24 hues of the active palette, with the active colour highlighted; tap changes the selection immediately.
- **Backup:**
  - Subtitle: `"You have no prior backups"` or `"Your most recent backup was taken <n> day(s) ago"`.
  - Button: **`Make a backup`** → opens `BackupActivity`.
- **Scan a code:** removed from 2E (covered by the persistent bottom-right QR orb).
- **Serving node:**
  - One colour-outlined block per subnet membership of the active identity; maximum **3 visible blocks** before becoming a vertically scrollable window with fade-edge scroll hinting.
  - Monospace `12 sp`, live-updated: `<ip> serving <Subnet alias> operated by <operator alias>` / `Attach.statusLine(...)`.
  - Tap → opens `AttachActivity` for the focused identity.
- **Nodes you run as `<active identity alias>`:**
  - One colour-outlined block per node operated as the active identity; maximum **3 visible blocks** before becoming a vertically scrollable window with fade-edge scroll hinting.
  - Monospace `12 sp`, live-updated: `<ip> serving <Subnet alias> operated by you as <active identity>` / `Attach.statusLine(...)`.
  - Tap → opens `OperatorActivity` for the selected node in **single-node management & destroy mode** (no launching / manual enrollment sections).
  - **Additional block at the end of the list:** `"Enroll an existing unattached node or launch a fresh node at a provider"` → opens full `OperatorActivity` for the focused identity.
- **Pair a new device to this identity:**
  - Subtitle: `"Attach this identity to a new mobile or desktop client and sync that device to this device's data."`
  - Tap → opens unified `PairingActivity` supporting both mobile-to-mobile and desktop pairing in the same interface (separate desktop row removed).
- **Board storage:**
  - Subtitle: `"<pool size> on this phone for each subnet's board, oldest posts are deleted first"` (default `50 MB`); tap → `AlertDialog` titled `Board storage, each subnet` (`10 MB`, `50 MB`, `200 MB`, `1 GB`).
- **Remove this identity:**
  - Muted red background (`Palette.DANGER_GROUND`) with **FN Gold (`Palette.CROWN_GOLD`) dexter pinstripes** (top-left to bottom-right diagonal pinstripes), no subtitle.
  - Tap → identity selection & confirmation dialog (`removeIdentity()`).

---

## Screen 3 — Messaging & Boards

### 3A. Direct Messages List (`ConversationsActivity.kt`) `[author, 2026-12-04]`
- Approved as-is.

### 3B. Direct Message Chat (`ConversationActivity.kt`) `[author, 2026-12-04]`
- **Per-message timestamps:** persisted as Unix seconds (`at: i64`) in `rhtn-ffi::threads` (`ThreadRecord::Said` / `ThreadMessage`, backward-compatible with legacy records carrying `at = 0`). Shown as local `h:mm a` inside each bubble (`<time> · <delivery>` on outgoing bubbles, `<time>` on incoming bubbles; omitted on legacy `at == 0` messages).
- **Date dividers in scrollback:** centered date label (`Today`, `Yesterday`, `MMM d`, or `MMM d, yyyy`) flanked by hairlines whenever the calendar day changes between messages.
- **Emoji, reactions & node-hosted custom stickers:** `☺` picker (tabbed **Emoji** / **Node stickers** backed by Request Type 18 `EmojiRequest` / `EmojiReply` storing WebP ≤ 64 KiB on nodes), inline `:shortcode:` / `:shortcode@<node>:` WebP rendering, standalone 112 dp WebP sticker messages, and long-press quick-react bar + toggleable reaction pills beneath bubbles.
- **Sender-attached link previews:** optional sender-side compose strip (`"Attach link preview for <host>?"`) fetches OpenGraph title, description, and tiny WebP thumbnail (≤ 12 KiB) at compose time and embeds it in the signed message envelope (`\u001Efn1:<json>`). Recipients never contact external URLs.
- **Direct P2P file transfer:** `+` menu → `"Send file (direct P2P)"` registers the local file with `LightDirect` (`CONTROL_FILE_FETCH = 3`) and posts an attachment card (`name`, `size`, `mime`, `sha256`, `transfer_id`). Tapping the card on the recipient's device opens a direct mutually authenticated QUIC connection to the sender's device, streams the file directly peer-to-peer (never touching the serving node's mailbox), verifies SHA-256 on arrival, and offers preview + `"Save to device"`.
- **Fueros-internal resource links (`fueros://resource?v=1&...`):** `+` menu → `"Link a Fueros resource"` inserts a `fueros://resource` link rendered as an interactive asset card that opens `ResourceActivity` at the asset's path (permission-checked by the hosting node, `wire-format.md` §11).

### 3C. Subnet Board Thread & Compose (`BoardActivity.kt`) `[author, 2026-12-04]`
- **Emoji, reactions & node-hosted custom stickers:** `☺` picker on both New Thread and Reply bars, standalone WebP sticker replies, inline `:shortcode:` WebP rendering, and long-press quick-react + toggleable reaction pills (stored as signed reaction posts folded out of the visible bubble stream).
- **Resource-hosted inline media:** `+ Resource media` / `+` button inserts `fueros://resource?v=1&...` links; links declaring an image MIME type (`image/webp`, `image/png`, `image/jpeg`, `image/gif`, `image/avif`) automatically fetch over authenticated `ResourceRequest` (`wire-format.md` §11) and render inline inside the post card (never touching clearnet).
- **Sender-attached link previews:** optional sender-side compose strip embeds text-only OpenGraph metadata (`url`, `title`, `description` — no thumbnail so posts fit cleanly inside 8 KiB `BOARD_TEXT_BYTES`). Recipients never contact external URLs.
- **Fueros-internal resource links:** also copyable from `ResourceActivity`'s `"Copy link"` button and dispatchable via `ScanActivity` (`ScanKind.RESOURCE`).

---

## Screen 4 — Operator Screens `[author, 2026-12-05]`

### 4A. Operator & Node Management (`OperatorActivity.kt`)
- **Everyday → Advanced → Destructive hierarchy:**
  - **Everyday (top):** Styled node cards (`Nodes you run` / `Selected node` in single-node mode from 2E) with subnet title, status pill (`Active`, `Unassigned`, `Needs enrollment`, `Did not start`), provider/zone subtitle, inline subnet assignment when unassigned, **`Open administration page`** (preserving the isolated frame for reference and third-party node admin surfaces), and **`Resource Store`**.
  - **One-time actions as single buttons opening full-screen sheets with russet pinned headers + `‹` back arrow (no bottom "Close"):**
    - **`Launch a new node`** opens a full-screen sheet (`OperatorUi.fullScreenSheet`): real section heading **`Cloud provider`** + prominent single-line picker button showing the system-determined default provider on first load, API token controls, **`Server sizing`** heading with explicit hardware subheading (`Recommended: 1–2 GB RAM, 1 vCPU, 25–50 GB storage`) followed by consequence subtext (region-ordering wall of text removed), single-line **`Region`** and **`Server size`** picker buttons, **`Launch & enroll`**, and below it a muted **`Advanced options`** section divider (`13sp bold muted`, matching User Options) with an expandable **`Launch on another provider or self-hosted server`** form (setup script generator with side-by-side **`Copy`** and **`Save to file`** buttons + manual address/token/endpoint enrollment).
    - **`Browse Resource Store`** opens `OfferingActivity`.
  - **Advanced options (below everyday options):** **`Move to a new machine`** full-screen sheet (works in both full and single-node mode), **`Enroll an existing node`** full-screen sheet, and **`View node-control SSH key`**.
  - **Destructive options (very bottom of each node card, FN Gold dexter pinstripes):**
    - Recoverable (`Forget this node locally`): **muted orange (`Palette.CAUTION_GROUND`) + FN Gold dexter pinstripes**.
    - Non-recoverable (`Destroy machine at <provider>`): **muted red (`Palette.DANGER_GROUND`) + FN Gold dexter pinstripes** (matching 2E's *Remove this identity*).
- **Plain-language progress with expandable raw logs:** `OperatorUi.ExpandableProgress` + `rhtn_shell::store::plain_status` show plain-language progress (`"<instance> launched by <provider> at <ip>"`, `"Downloading node image…"`, `"Enrolling…"`) with raw logs collapsed behind an unobtrusive **`Details ▸`** toggle.

### 4B. Node Administration Surface (`NodePageActivity.kt`, `crates/daemon/src/operator.rs`)
- **Pinned header bar** with node label, **`+ Apps`** shortcut (opens Resource Store targeting this node), and **`↻`** refresh button; auto-refreshes when returning from `ActActivity`.
- **Clean zero-JS daemon HTML/CSS** matching light/dark brand surfaces (rounded cards, pill tabs, button-styled `rhtn-act:` links) while preserving strict zero-JS frame isolation (`Frames.node`, `Frames.wall`).
- **Client-migrated workflows removed from the node page & plain-language controls:** `install` (moved to the light client's Resource Store), `move`, and `runner-refresh` stay declared on `GET /node/acts` for clients and are omitted from the HTML page. Clunky `"Acts"` / `"Make this act"` headings and button labels are replaced with **`Node controls`**, **`<details><summary>Advanced options</summary>`**, and verb-specific buttons (`Upgrade node`, `Check running packages`, `Grant access`, `Apply grant`, etc.).

### 4C. In-App Resource Store & Package Install (`OfferingActivity.kt`, `rhtn_shell::store`)
- **Two tabs when opened directly:** **`Resource Store`** (default, fetching `https://sarcina.co/fuerosnet/catalog.json` with configurable registry URL) and **`Link / QR`** (QR scan or manual `fueros://install?...` paste).
- **Structured untrusted-offering review:** parses the offering through `packageOfferingRead` and summarizes declared roles, budgets, host API, and media declarations via `rhtn_shell::store::manifest_summary` (with raw TOML behind **`Raw manifest ▸`**), node dropdown picker (no free-text IP entry), collapsed authority/port overrides, and **`Continue to confirm`** → `ActActivity`.

### 4D. Declared Act Confirmation (`ActActivity.kt`)
- **Pinned header bar** (`Screen.pinnedPage`) updated to the declared act's human label, explicit **Host key required** warning card when `brings` is `HOST_KEY` or `SIGNED_RUNNER`, styled parameter cards, plain-language `ExpandableProgress` with **`Details ▸`** raw reply toggle, **`Choose who may use it`** follow-up after package install, and **`Done`** returning cleanly to `NodePageActivity`.
