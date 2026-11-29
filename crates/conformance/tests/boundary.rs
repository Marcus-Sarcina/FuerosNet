//! The newly implemented application boundary against a real serving node.
use rhtn_ffi::{client::Participant,device::*,types::*};
use rhtn_crypto::identity::testkit::test_identity;
use std::sync::Arc;
struct Shell;
impl Camera for Shell {fn capture(&self,_:Ask)->Vec<u8>{vec![7;64]} fn probe(&self)->Vec<u8>{vec![7;64]}}
impl Clock for Shell {fn now_ms(&self)->u64 {1_800_000_000_000} fn wait_ms(&self,_:u64){}}
impl Random for Shell {fn fill(&self,n:u32)->Vec<u8>{vec![19;n as usize]}}
impl Operator for Shell {fn ask(&self,_:String)->bool {true}}
impl Notices for Shell {fn told(&self,_:Told){}}
impl Storage for Shell {fn read(&self,_:String)->Option<Vec<u8>>{None} fn write(&self,_:String,_:Vec<u8>)->bool{true} fn append(&self,_:String,_:Vec<u8>)->bool{false} fn size(&self,_:String)->u64{0} fn read_at(&self,_:String,_:u64,_:u32)->Option<Vec<u8>>{None}}
// 2026-09-27: the platform gained a custody object; unsealed by declaration
// repairs compilation without touching what any test asserts
impl Custody for Shell {fn key(&self)->Option<Vec<u8>>{None} fn keep(&self,_:Vec<u8>)->bool{false} fn unsealed(&self)->bool{true}}
fn platform()->Arc<Platform> {let s=Arc::new(Shell);Arc::new(Platform {camera:s.clone(),clock:s.clone(),random:s.clone(),operator:s.clone(),notices:s.clone(),storage:s.clone(),custody:s,diagnostics:Arc::new(Silent),engine:None})}
fn seeds(n:&str)->Vec<u8> {let mut b=rhtn_codec::cose::sha256(format!("rhtn-test-vectors:{n}:ed25519-seed").as_bytes()).to_vec();b.extend(rhtn_codec::cose::sha256(format!("rhtn-test-vectors:{n}:ml-dsa-65-seed").as_bytes()));b}

#[tokio::test(flavor="multi_thread",worker_threads=4)]
async fn s03_ffi_send_must_report_a_refused_relay_submission() {
 use rhtn_node::{view::NodeView,runtime::LiveNode,resolution::{AnchorTable,Ingestion}};
 use rhtn_archive::tx::{Locator,Seqno};
 use rhtn_transport::{session::NodeConfig,tls::Pins};
 let (a,b,c)=(test_identity("alice"),Arc::new(test_identity("bob")),test_identity("carol"));
 let ids=vec![a.public.clone(),b.public.clone(),c.public.clone()];let pins=Pins::new();for id in &ids {pins.pin_identity(id);}
 let view=NodeView::new(b.clone(),Locator::root(b.public.keyhash,Seqno {series:1,counter:0}));
 let mut cfg=NodeConfig::defaults(b.clone(),pins,30);cfg.queue_cap=Some(0);
 let node=LiveNode::start(cfg,view,ids.clone(),AnchorTable::new(0,Ingestion::UnverifiedGossip));
 assert!(node.node.serves(&c.public.keyhash),"control: the node serves Carol");
 let known:Vec<Vec<u8>>=ids.iter().map(|i|i.key_material()).collect();
 // 2026-11-20, slice 2: a message is sealed to its recipient, so Alice holds
 // Carol's introduction, which carries her encryption key
 let k2=known.clone();
 let carol=tokio::task::spawn_blocking(move ||Participant::start(seeds("carol"),k2,platform()).unwrap()).await.unwrap();
 let intro=carol.own_introduction().unwrap();
 let p=Arc::new(tokio::task::spawn_blocking(move ||Participant::start(seeds("alice"),known,platform()).unwrap()).await.unwrap());
 let q=p.clone();tokio::task::spawn_blocking(move ||q.take_introduction(intro)).await.unwrap().unwrap();
 let (q,addr,bid,cid)=(p.clone(),node.addr.to_string(),b.public.keyhash.to_vec(),c.public.keyhash.to_vec());
 tokio::task::spawn_blocking(move ||q.attach(bid,vec![addr],vec![cid])).await.unwrap().unwrap();
 let recipient=c.public.keyhash;
 assert!(matches!(node.node.enqueue(recipient,vec![1],1),Err(rhtn_transport::queue::Refusal::AtCap)),"control: configured queue bound refuses delivery for this recipient");
 let q=p.clone();let sent=tokio::task::spawn_blocking(move ||q.send(recipient.to_vec(),KIND_APPLICATION,b"message that cannot be taken".to_vec())).await.unwrap();
 assert_eq!(node.node.queued(&recipient),0,"control: no message was queued");
 node.endpoint.close(0u32.into(),b"done");
 assert!(sent.is_err(),"light-client section 9: the shell must receive the serving node's refusal instead of success; got {sent:?}");
}

#[test]
fn b01_named_ceremony_passthrough_preserves_consent_binding() {
    use rhtn_client::query::{VerificationQuery,consent_verifies};
    let ids=[test_identity("alice").public,test_identity("bob").public,test_identity("carol").public];
    let known=ids.iter().map(|i|i.key_material()).collect::<Vec<_>>();
    let alice=Participant::start(seeds("alice"),known.clone(),platform()).unwrap();
    let bob=Participant::start(seeds("bob"),known,platform()).unwrap();
    alice.begin(Some(ids[1].keyhash.to_vec()),vec![ids[2].keyhash.to_vec()],true).unwrap();
    bob.begin(Some(ids[0].keyhash.to_vec()),vec![ids[2].keyhash.to_vec()],false).unwrap();
    // the opening crosses as bytes since 2026-10-01 (W 14.3): two QRs each
    // way, then the bearer's load, and the kernel checks each against the
    // ceremony's own state
    let (oa,ob)=(alice.optical_contribution().unwrap(),bob.optical_contribution().unwrap());
    alice.take_optical(ob).unwrap(); bob.take_optical(oa).unwrap();
    let (ta,tb)=(alice.transcript_confirm().unwrap(),bob.transcript_confirm().unwrap());
    let cid=alice.take_transcript(tb).unwrap(); bob.take_transcript(ta).unwrap();
    alice.take_intent_carriage(ids[1].keyhash.to_vec(),bob.intent_carriage().unwrap()).unwrap();
    let query=VerificationQuery {subject:ids[0].keyhash,querier:ids[1].keyhash,ceremony_id:cid.try_into().unwrap(),profile:vec![1],template_version:1,verifier:ids[2].keyhash};
    let out=alice.consent(query.encode()).unwrap();
    let exported=out.as_ref().is_some_and(|b|consent_verifies(&ids[0],&b.consent,&query.query_id()));
    // The former blanket ban is superseded by D 14.1.0 / L 9 named opaque pass-through.
    // This control verifies binding only; it does not certify a shipping shell never interprets or routes routine wire data.
    assert!(exported,"the named ceremony exchange must preserve the consent/query binding");
}
