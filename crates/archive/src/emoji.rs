//! Node-hosted custom emoji/stickers (small WebP ≤ 64 KiB, Request Type 18):
//! listing the shortcodes hosted by a node and fetching one WebP payload by
//! shortcode.

use rhtn_codec::bounds::{EMOJI_IMAGE_BYTES, EMOJI_LIST_ENTRIES, EMOJI_NAME_BYTES};
use rhtn_codec::cbor::{Item, map_get, parse_all};
use rhtn_codec::encode::{emit_array_head, emit_bstr, emit_map_head, emit_tstr, emit_uint};
use rhtn_codec::schema::{self, Family};

/// Bidirectional request type number for `EmojiRequest` (§9.2).
pub const REQUEST_EMOJI: u64 = 18;

/// Error code in `EmojiReply` field 4 when the requested shortcode is not hosted.
pub const FAIL_UNKNOWN: u64 = 1;

/// Metadata for one node-hosted custom emoji/sticker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiMeta {
    /// Shortcode (`[a-z0-9_-]{2..32}`).
    pub name: String,
    /// SHA-256 digest of the WebP bytes.
    pub sha256: [u8; 32],
    /// Exact byte length of the WebP image.
    pub size: u64,
}

/// Request sent by an attached client to list (`name: None`) or fetch one
/// (`name: Some(shortcode)`) node-hosted custom WebP emoji/sticker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiRequest {
    /// 16-byte request nonce echoed in the reply.
    pub nonce: [u8; 16],
    /// Shortcode to fetch, or `None` to list all hosted emoji on this node.
    pub name: Option<String>,
}

impl EmojiRequest {
    /// Encode as deterministic CBOR.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        emit_map_head(&mut out, 1 + usize::from(self.name.is_some()));
        emit_uint(&mut out, 1);
        emit_bstr(&mut out, &self.nonce);
        if let Some(ref name) = self.name {
            emit_uint(&mut out, 2);
            emit_tstr(&mut out, name);
        }
        out
    }

    /// Decode and validate against `Family::EmojiRequest`.
    pub fn decode(b: &[u8]) -> Result<Self, String> {
        schema::check_unsigned(Family::EmojiRequest, b, 0).map_err(|e| e.0.to_string())?;
        let Item::Map(ref f) = parse_all(b).map_err(|e| e.0.to_string())? else {
            return Err("emoji request not a map".into());
        };
        let nonce: [u8; 16] = match map_get(f, 1) {
            Some(Item::Bytes(r)) => b[r.clone()].try_into().map_err(|_| "nonce length")?,
            _ => return Err("missing nonce".into()),
        };
        let name = match map_get(f, 2) {
            Some(Item::Text(r)) => {
                let s = std::str::from_utf8(&b[r.clone()]).map_err(|_| "bad utf8")?;
                if s.len() < 2 || s.len() > EMOJI_NAME_BYTES {
                    return Err("emoji name length".into());
                }
                Some(s.to_string())
            }
            None => None,
            _ => return Err("bad emoji name".into()),
        };
        Ok(Self { nonce, name })
    }
}

/// Reply returned by a node for an [`EmojiRequest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiReply {
    /// Echoed 16-byte nonce.
    pub nonce: [u8; 16],
    /// Listed custom emoji metadata (present on list requests when non-empty).
    pub list: Vec<EmojiMeta>,
    /// WebP image bytes (present on fetch requests when found).
    pub webp: Option<Vec<u8>>,
    /// Error code (e.g. [`FAIL_UNKNOWN`]) when a fetch misses.
    pub code: Option<u64>,
}

impl EmojiReply {
    /// Encode as deterministic CBOR (omitting empty optional fields per §1.2).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let count = 1
            + usize::from(!self.list.is_empty())
            + usize::from(self.webp.is_some())
            + usize::from(self.code.is_some());
        emit_map_head(&mut out, count);
        emit_uint(&mut out, 1);
        emit_bstr(&mut out, &self.nonce);
        if !self.list.is_empty() {
            let items: Vec<&EmojiMeta> = self.list.iter().take(EMOJI_LIST_ENTRIES).collect();
            emit_uint(&mut out, 2);
            emit_array_head(&mut out, items.len());
            for m in items {
                emit_array_head(&mut out, 3);
                emit_tstr(&mut out, &m.name);
                emit_bstr(&mut out, &m.sha256);
                emit_uint(&mut out, m.size);
            }
        }
        if let Some(ref w) = self.webp {
            emit_uint(&mut out, 3);
            emit_bstr(&mut out, w);
        }
        if let Some(c) = self.code {
            emit_uint(&mut out, 4);
            emit_uint(&mut out, c);
        }
        out
    }

    /// Decode and validate against `Family::EmojiReply`.
    pub fn decode(b: &[u8]) -> Result<Self, String> {
        schema::check_unsigned(Family::EmojiReply, b, 0).map_err(|e| e.0.to_string())?;
        let Item::Map(ref f) = parse_all(b).map_err(|e| e.0.to_string())? else {
            return Err("emoji reply not a map".into());
        };
        let nonce: [u8; 16] = match map_get(f, 1) {
            Some(Item::Bytes(r)) => b[r.clone()].try_into().map_err(|_| "nonce length")?,
            _ => return Err("missing nonce".into()),
        };
        let mut list = Vec::new();
        if let Some(Item::Array(items)) = map_get(f, 2) {
            for item in items {
                let Item::Array(triple) = item else {
                    return Err("emoji item not array".into());
                };
                let [Item::Text(nr), Item::Bytes(sr), Item::Uint(size)] = triple.as_slice() else {
                    return Err("emoji item shape".into());
                };
                let name = std::str::from_utf8(&b[nr.clone()])
                    .map_err(|_| "bad utf8")?
                    .to_string();
                let sha256: [u8; 32] = b[sr.clone()].try_into().map_err(|_| "sha length")?;
                list.push(EmojiMeta {
                    name,
                    sha256,
                    size: *size,
                });
            }
        }
        let webp = match map_get(f, 3) {
            Some(Item::Bytes(r)) => {
                if r.is_empty() || r.len() > EMOJI_IMAGE_BYTES {
                    return Err("webp size out of range".into());
                }
                Some(b[r.clone()].to_vec())
            }
            None => None,
            _ => return Err("bad webp field".into()),
        };
        let code = match map_get(f, 4) {
            Some(Item::Uint(c)) => Some(*c),
            None => None,
            _ => return Err("bad code field".into()),
        };
        Ok(Self {
            nonce,
            list,
            webp,
            code,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_request_and_reply_round_trip() {
        let req = EmojiRequest {
            nonce: [7u8; 16],
            name: Some("crown".into()),
        };
        assert_eq!(EmojiRequest::decode(&req.encode()), Ok(req));
        let list_req = EmojiRequest {
            nonce: [8u8; 16],
            name: None,
        };
        assert_eq!(EmojiRequest::decode(&list_req.encode()), Ok(list_req));

        let reply = EmojiReply {
            nonce: [8u8; 16],
            list: vec![EmojiMeta {
                name: "crown".into(),
                sha256: [0xAB; 32],
                size: 512,
            }],
            webp: None,
            code: None,
        };
        assert_eq!(EmojiReply::decode(&reply.encode()), Ok(reply));
    }
}
