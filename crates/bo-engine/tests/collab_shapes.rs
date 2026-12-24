//! Shapes and pictures of a shared workbook (`bo_engine::sheet::collab::shapes`): replicas that
//! merge them one by one, together with an older build that only knows whole sheets.
//!
//! The older build is this engine with what it adds taken out of every frame it sends and
//! receives; the real one was tried by hand (docs/collab-coverage.md).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use bo_collab::{Change, Session, Step};
use bo_engine::{CollabChange, SheetEngine};
use serde_json::{json, Value};

struct Peer {
    engine: SheetEngine,
    replica: Session,
    old: bool,
    /// Bytes this peer has sent.
    sent: usize,
}

fn to_replica(c: &CollabChange) -> Change {
    serde_json::from_value(serde_json::to_value(c).unwrap()).unwrap()
}

/// What an older build understands (and writes) of a change.
fn as_old(mut c: Change) -> Change {
    c.meta.retain(|k, _| k != "soe" && !k.starts_with("so:"));
    for (k, v) in &mut c.meta {
        if let (true, Some(j)) = (k.starts_with("sh:"), v.as_mut()) {
            let mut e: Value = serde_json::from_str(j).unwrap();
            e.as_object_mut().unwrap().remove("m");
            *j = e.to_string();
        }
    }
    c
}

impl Peer {
    fn new(id: u64, old: bool) -> Peer {
        let mut engine = SheetEngine::new();
        engine.set_locale("en-US");
        engine.new_workbook("chung.xlsx").unwrap();
        Peer {
            engine,
            replica: Session::with_client_id(id),
            old,
            sent: 0,
        }
    }

    fn share(&mut self) {
        let mut c = to_replica(&self.engine.collab_local().unwrap());
        if self.old {
            c = as_old(c);
        }
        self.replica.stop_capturing();
        self.replica.apply_local(&c).unwrap();
    }

    fn exec(&mut self, cmd: &Value) -> Value {
        let r = self.engine.exec_json(&cmd.to_string()).unwrap();
        self.share();
        serde_json::from_str(&r).unwrap()
    }

    fn apply(&mut self, ch: Change) {
        let ch = if self.old { as_old(ch) } else { ch };
        let ch: CollabChange = serde_json::from_value(serde_json::to_value(ch).unwrap()).unwrap();
        if ch.is_empty() {
            return;
        }
        self.engine.collab_apply(&ch).unwrap();
        let back = self.engine.collab_local().unwrap();
        assert!(back.is_empty(), "echo: {back:?}");
    }

    fn pull(&mut self) {
        let ch = self.replica.take_remote();
        self.apply(ch);
    }

    /// What the host does when it looks at the room.
    fn sync(&mut self, old: bool, leader: bool, settled: bool) {
        let (c, _) = self.engine.collab_sync(old, leader, settled).unwrap();
        self.replica.seed(&to_replica(&c)).unwrap();
    }

    fn put(&mut self, name: &str, x: f64) {
        self.exec(
            &json!({ "cmd": "putDrawing", "sheet": 0, "rect": [x, 40, 60, 30],
            "shape": "rect", "name": name }),
        );
    }

    fn at(&self, name: &str) -> usize {
        let i = self.names().iter().position(|n| n == name);
        i.unwrap_or_else(|| panic!("no {name}"))
    }

    fn shift(&mut self, name: &str, by: [f64; 2]) {
        let i = self.at(name);
        self.exec(&json!({ "cmd": "moveShape", "sheet": 0, "index": i, "by": by }));
    }

    fn delete(&mut self, name: &str) {
        let i = self.at(name);
        self.exec(&json!({ "cmd": "deleteShape", "sheet": 0, "index": i }));
    }

    fn undo(&mut self) {
        assert!(self.replica.undo());
        self.pull();
    }

    fn step(&mut self, redo: bool) -> Step {
        let r = self.replica.step(redo);
        self.pull();
        r
    }

    fn input(&self, row: u32) -> String {
        self.engine.cell(0, row, 0).unwrap().input
    }

    fn type_in(&mut self, row: u32, text: &str) {
        self.engine
            .set_inputs(0, &[(row, 0, text.to_owned())])
            .unwrap();
        self.share();
    }

    fn names(&self) -> Vec<String> {
        let ws = &self.engine.workbook().unwrap().sheets[0];
        ws.shape_groups
            .iter()
            .map(|g| {
                let at = g.grp_sp.find("name=\"").unwrap() + 6;
                // Without the number the engine gives it.
                g.grp_sp[at..].split(['"', ' ']).next().unwrap().to_owned()
            })
            .collect()
    }

    fn sorted(&self) -> Vec<String> {
        let mut v = self.names();
        v.sort();
        v
    }

    /// Everything about the shapes that replicas must agree on.
    fn view(&self) -> Vec<String> {
        let ws = &self.engine.workbook().unwrap().sheets[0];
        let mut v: Vec<String> = ws
            .shape_groups
            .iter()
            .map(|g| {
                format!(
                    "{:?} {:?} {:?} {:?} {:?} {:?} {} {:?}",
                    g.z, g.from, g.to, g.from_off, g.to_off, g.ext, g.grp_sp, g.images
                )
            })
            .collect();
        v.sort();
        v
    }

    fn meta(&self, prefix: &str) -> Vec<String> {
        // A fresh replica's view of the shared state.
        let mut s = Session::with_client_id(999);
        s.load_snapshot(&self.replica.snapshot()).unwrap();
        let all = s.full_state().meta;
        all.into_iter()
            .filter(|(k, v)| k.starts_with(prefix) && v.is_some())
            .map(|(k, _)| k)
            .collect()
    }

    fn open_room(&self) -> bool {
        let mut s = Session::with_client_id(999);
        s.load_snapshot(&self.replica.snapshot()).unwrap();
        (s.full_state().meta.get("soe").cloned().flatten())
            .is_some_and(|j| j.contains("\"open\":true"))
    }
}

/// Exchanges everything between everybody.
fn settle(all: &mut [&mut Peer]) {
    for _ in 0..4 {
        for i in 0..all.len() {
            for f in all[i].replica.drain_outbox() {
                all[i].sent += f.len();
                for j in 0..all.len() {
                    if i != j {
                        for r in all[j].replica.receive(&f).unwrap() {
                            all[i].replica.receive(&r).unwrap();
                        }
                    }
                }
            }
        }
        for p in all.iter_mut() {
            p.pull();
        }
    }
}

/// Connects `from` (new to the room, or back after a while) with the others.
fn connect(from: &mut Peer, others: &mut [&mut Peer]) {
    for o in others.iter_mut() {
        let s = from.replica.start().unwrap();
        for r in o.replica.receive(&s).unwrap() {
            from.replica.receive(&r).unwrap();
        }
        let s = o.replica.start().unwrap();
        for r in from.replica.receive(&s).unwrap() {
            o.replica.receive(&r).unwrap();
        }
        o.pull();
    }
    from.pull();
}

fn join(id: u64, old: bool, others: &mut [&mut Peer]) -> Peer {
    let mut p = Peer::new(id, old);
    p.engine.collab_start(false, id).unwrap();
    connect(&mut p, others);
    p
}

fn seeded(id: u64, old: bool) -> Peer {
    let mut a = Peer::new(id, old);
    let mut c = to_replica(&a.engine.collab_start(true, id).unwrap());
    if old {
        c = as_old(c);
    }
    a.replica.seed(&c).unwrap();
    a
}

/// Two new builds in an open room.
fn pair() -> (Peer, Peer) {
    let mut a = seeded(1, false);
    let mut b = join(2, false, &mut [&mut a]);
    a.sync(false, true, true);
    b.sync(false, false, true);
    settle(&mut [&mut a, &mut b]);
    assert!(a.open_room());
    (a, b)
}

fn agree(all: &[&Peer]) {
    for p in &all[1..] {
        assert_eq!(all[0].view(), p.view());
    }
}

#[test]
fn shapes_added_at_once_stay_and_a_late_joiner_gets_them() {
    let (mut a, mut b) = pair();
    a.put("A", 10.0);
    b.put("B", 200.0);
    settle(&mut [&mut a, &mut b]);
    assert_eq!(a.sorted(), ["A", "B"]);
    agree(&[&a, &b]);
    let c = join(3, false, &mut [&mut a, &mut b]);
    agree(&[&a, &c]);
}

#[test]
fn pictures_added_at_once_keep_their_own_bytes() {
    let (mut a, mut b) = pair();
    let png = |n: u8| {
        let mut img = tiny_png();
        img.extend([n; 40]);
        base64::engine::general_purpose::STANDARD.encode(img)
    };
    for (p, n) in [(&mut a, 1), (&mut b, 2)] {
        p.exec(
            &json!({ "cmd": "putDrawing", "sheet": 0, "rect": [10, 40, 60, 30],
            "image": png(n), "name": format!("P{n}") }),
        );
    }
    settle(&mut [&mut a, &mut b]);
    assert_eq!(a.sorted(), ["P1", "P2"]);
    agree(&[&a, &b]);
    let ws = &a.engine.workbook().unwrap().sheets[0];
    let (x, y) = (&ws.shape_groups[0].images[0], &ws.shape_groups[1].images[0]);
    assert!(x.0 != y.0 && x.1 != y.1);
    // The bytes travel once: a move sends little.
    a.sent = 0;
    a.shift("P1", [5.0, 0.0]);
    settle(&mut [&mut a, &mut b]);
    agree(&[&a, &b]);
    let blobs = {
        let mut s = Session::with_client_id(999);
        s.load_snapshot(&a.replica.snapshot()).unwrap();
        s.full_state().blobs.len()
    };
    assert_eq!(blobs, 2);
}

#[test]
fn a_moved_shape_follows_rows_inserted_meanwhile() {
    let (mut a, mut b) = pair();
    a.put("A", 10.0);
    settle(&mut [&mut a, &mut b]);
    let row = a.engine.workbook().unwrap().sheets[0].shape_groups[0]
        .from
        .row;
    a.shift("A", [100.0, 0.0]);
    b.engine.structural(0, true, 0, 3, false).unwrap();
    b.share();
    settle(&mut [&mut a, &mut b]);
    agree(&[&a, &b]);
    let g = &a.engine.workbook().unwrap().sheets[0].shape_groups[0];
    assert_eq!(g.from.row, row + 3);
    assert!(g.from.col > 0);
}

#[test]
fn concurrent_delete_edit_and_group_converge() {
    let (mut a, mut b) = pair();
    for (i, n) in ["A", "B", "C"].iter().enumerate() {
        a.put(n, 10.0 + 100.0 * i as f64);
    }
    settle(&mut [&mut a, &mut b]);
    // Deleted here, moved there.
    a.delete("A");
    b.shift("A", [0.0, 50.0]);
    settle(&mut [&mut a, &mut b]);
    agree(&[&a, &b]);
    // Grouped here, moved there: nothing is lost.
    let (i, j) = (a.at("B"), a.at("C"));
    a.exec(&json!({ "cmd": "groupShapes", "sheet": 0, "indexes": [i, j] }));
    b.shift("C", [0.0, 50.0]);
    settle(&mut [&mut a, &mut b]);
    agree(&[&a, &b]);
    assert!(a.view().iter().any(|v| v.contains("grpSp")));
}

#[test]
fn undo_takes_back_only_ones_own_shape() {
    let (mut a, mut b) = pair();
    a.put("A", 10.0);
    settle(&mut [&mut a, &mut b]);
    b.put("B", 200.0);
    settle(&mut [&mut a, &mut b]);
    a.undo();
    settle(&mut [&mut a, &mut b]);
    assert_eq!(b.sorted(), ["B"]);
    agree(&[&a, &b]);
}

// ---------------------------------------------------------------- with an older build

/// Condition 1: before the older build's way holds, `sh:` has every shape; in a room of newer
/// builds the copy is brought up to date when it is quiet.
#[test]
fn the_copy_is_complete_before_an_older_build_takes_part() {
    let (mut a, mut b) = pair();
    a.put("A", 10.0);
    b.put("B", 200.0);
    settle(&mut [&mut a, &mut b]);
    // Quiet: one client repairs the copy, and only once.
    a.sync(false, true, true);
    b.sync(false, false, true);
    settle(&mut [&mut a, &mut b]);
    a.sent = 0;
    a.sync(false, true, true);
    settle(&mut [&mut a, &mut b]);
    assert_eq!(a.sent, 0);
    // Not yet copied when the older build comes in.
    b.put("C", 300.0);
    settle(&mut [&mut a, &mut b]);
    let mut o = join(9, true, &mut [&mut a, &mut b]);
    a.sync(true, true, false);
    b.sync(true, false, false);
    settle(&mut [&mut a, &mut b, &mut o]);
    assert!(!a.open_room());
    assert_eq!(o.sorted(), ["A", "B", "C"]);
    agree(&[&a, &b, &o]);
    // Everybody can go on, and the older build's work arrives.
    o.put("O", 400.0);
    settle(&mut [&mut a, &mut b, &mut o]);
    b.shift("O", [0.0, 60.0]);
    settle(&mut [&mut a, &mut b, &mut o]);
    a.sync(true, true, true);
    settle(&mut [&mut a, &mut b, &mut o]);
    assert_eq!(a.sorted(), ["A", "B", "C", "O"]);
    agree(&[&a, &b, &o]);
}

/// Condition 5: an older build that never said it was there.
#[test]
fn an_unannounced_older_build_closes_the_room_with_its_changes() {
    let (mut a, mut b) = pair();
    a.put("A", 10.0);
    a.put("B", 200.0);
    settle(&mut [&mut a, &mut b]);
    a.sync(false, true, true);
    settle(&mut [&mut a, &mut b]);
    let mut o = join(9, true, &mut [&mut a, &mut b]);
    // It has A and B; meanwhile C is added and is only in the entries.
    b.put("C", 300.0);
    o.delete("A");
    o.shift("B", [0.0, 70.0]);
    o.put("O", 400.0);
    settle(&mut [&mut a, &mut b, &mut o]);
    a.sync(false, true, false);
    settle(&mut [&mut a, &mut b, &mut o]);
    assert!(!b.open_room());
    assert_eq!(a.sorted(), ["B", "C", "O"]);
    agree(&[&a, &b, &o]);
    // The way out: gone for long enough.
    drop(o);
    a.sync(false, true, true);
    settle(&mut [&mut a, &mut b]);
    assert!(b.open_room());
    agree(&[&a, &b]);
    assert_eq!(b.sorted(), ["B", "C", "O"]);
}

/// Condition 1, the race: the older build's `sh:`, written before it saw the complete one, wins.
#[test]
fn a_racing_copy_of_an_older_build_does_not_lose_a_new_shape() {
    for id in [0, 9] {
        let (mut a, mut b) = pair();
        let mut o = join(id, true, &mut [&mut a, &mut b]);
        b.put("C", 300.0);
        settle(&mut [&mut a, &mut b]);
        o.replica.drain_outbox();
        // Closing and the older build's edit cross.
        a.sync(true, true, false);
        o.put("O", 400.0);
        settle(&mut [&mut a, &mut b, &mut o]);
        a.sync(true, true, false);
        settle(&mut [&mut a, &mut b, &mut o]);
        a.sync(true, true, true);
        settle(&mut [&mut a, &mut b, &mut o]);
        assert!(a.names().contains(&"C".to_owned()), "client {id}");
        agree(&[&a, &b, &o]);
        assert_eq!(a.meta("so:"), [""; 0]);
    }
}

/// What an older build does to a shape it has just got holds: deleted stays deleted, moved moved.
#[test]
fn changes_an_older_build_makes_right_after_joining_hold() {
    let (mut a, mut b) = pair();
    for (i, n) in ["A", "B", "C"].iter().enumerate() {
        a.put(n, 10.0 + 100.0 * i as f64);
    }
    settle(&mut [&mut a, &mut b]);
    let mut o = join(9, true, &mut [&mut a, &mut b]);
    a.sync(true, true, false);
    settle(&mut [&mut a, &mut b, &mut o]);
    o.delete("B");
    o.shift("C", [0.0, 90.0]);
    let want = o.view();
    settle(&mut [&mut a, &mut b, &mut o]);
    for settled in [false, true] {
        a.sync(true, true, settled);
        settle(&mut [&mut a, &mut b, &mut o]);
        assert_eq!(a.view(), want, "settled: {settled}");
        agree(&[&a, &b, &o]);
    }
    assert_eq!(a.meta("so:"), [""; 0]);
}

/// Condition 2: one client (or two that both think so) republishes while another edits.
#[test]
fn opening_the_room_keeps_an_edit_made_meanwhile() {
    for two in [false, true] {
        let mut a = seeded(1, false);
        let mut b = join(2, false, &mut [&mut a]);
        a.sync(true, true, false);
        b.sync(true, false, false);
        for (i, n) in ["A", "B"].iter().enumerate() {
            a.put(n, 10.0 + 100.0 * i as f64);
        }
        settle(&mut [&mut a, &mut b]);
        a.sync(true, true, true);
        settle(&mut [&mut a, &mut b]);
        a.sync(false, true, true);
        if two {
            b.sync(false, true, true);
        }
        b.shift("A", [0.0, 90.0]);
        b.delete("B");
        b.put("C", 300.0);
        let want = b.view();
        settle(&mut [&mut a, &mut b]);
        assert!(a.open_room());
        agree(&[&a, &b]);
        assert_eq!(a.view(), want, "two: {two}");
        a.sync(false, true, true);
        settle(&mut [&mut a, &mut b]);
        agree(&[&a, &b]);
        assert_eq!(a.view(), want);
    }
}

/// Condition 3: back from offline after the room changed its mode, once and twice.
#[test]
fn offline_edits_survive_the_changes_of_mode() {
    for reopened in [false, true] {
        let (mut a, mut b) = pair();
        for (i, n) in ["A", "B", "X"].iter().enumerate() {
            a.put(n, 10.0 + 100.0 * i as f64);
        }
        settle(&mut [&mut a, &mut b]);
        a.sync(false, true, true);
        settle(&mut [&mut a, &mut b]);
        // B goes offline and works on.
        b.put("N", 400.0);
        b.delete("A");
        b.replica.drain_outbox();
        // Meanwhile an older build is there, deletes X, adds O.
        let mut o = join(9, true, &mut [&mut a]);
        a.sync(true, true, false);
        settle(&mut [&mut a, &mut o]);
        o.delete("X");
        o.put("O", 500.0);
        settle(&mut [&mut a, &mut o]);
        a.sync(true, true, true);
        settle(&mut [&mut a, &mut o]);
        if reopened {
            drop(o);
            a.sync(false, true, true);
            assert!(a.open_room());
            connect(&mut b, &mut [&mut a]);
            settle(&mut [&mut a, &mut b]);
            assert_eq!(a.sorted(), ["B", "N", "O"]);
            a.sync(false, true, true);
            settle(&mut [&mut a, &mut b]);
            agree(&[&a, &b]);
        } else {
            connect(&mut b, &mut [&mut a, &mut o]);
            settle(&mut [&mut a, &mut b, &mut o]);
            a.sync(true, true, false);
            settle(&mut [&mut a, &mut b, &mut o]);
            agree(&[&a, &b, &o]);
        }
        assert_eq!(a.sorted(), ["B", "N", "O"], "reopened: {reopened}");
    }
}

/// Condition 6: undo after the mode changed, both ways.
#[test]
fn undo_after_a_change_of_mode_leaves_the_shapes_of_others() {
    let (mut a, mut b) = pair();
    a.put("A", 10.0);
    settle(&mut [&mut a, &mut b]);
    b.put("B", 200.0);
    settle(&mut [&mut a, &mut b]);
    let mut o = join(9, true, &mut [&mut a, &mut b]);
    a.sync(true, true, false);
    settle(&mut [&mut a, &mut b, &mut o]);
    o.put("O", 400.0);
    settle(&mut [&mut a, &mut b, &mut o]);
    a.sync(true, true, true);
    settle(&mut [&mut a, &mut b, &mut o]);
    // The entry this step had made went with the mode: the step is spent, A stays.
    assert!(!a.replica.undo());
    a.pull();
    settle(&mut [&mut a, &mut b, &mut o]);
    assert_eq!(b.sorted(), ["A", "B", "O"]);
    a.sync(true, true, true);
    settle(&mut [&mut a, &mut b, &mut o]);
    for n in ["B", "O"] {
        assert!(b.names().contains(&n.to_owned()), "{:?}", b.names());
    }
    agree(&[&a, &b, &o]);
    // An edit of the closed room, undone in the open one.
    a.put("Z", 500.0);
    settle(&mut [&mut a, &mut b, &mut o]);
    drop(o);
    a.sync(false, true, true);
    settle(&mut [&mut a, &mut b]);
    b.put("Y", 600.0);
    settle(&mut [&mut a, &mut b]);
    a.replica.undo();
    a.pull();
    settle(&mut [&mut a, &mut b]);
    a.sync(false, true, true);
    settle(&mut [&mut a, &mut b]);
    for n in ["B", "O", "Y"] {
        assert!(b.names().contains(&n.to_owned()), "{:?}", b.names());
    }
    agree(&[&a, &b]);
}

/// An edit from before the mode changed is undone, or nothing changes and the host learns it.
#[test]
fn a_step_out_of_reach_of_undo_is_reported() {
    for what in ["add", "move", "delete"] {
        let (mut a, mut b) = pair();
        b.put("B", 200.0);
        settle(&mut [&mut a, &mut b]);
        a.exec(
            &json!({ "cmd": "putDrawing", "sheet": 0, "rect": [10, 40, 60, 30],
            "shape": "rect", "name": "A" }),
        );
        settle(&mut [&mut a, &mut b]);
        let was = a.view();
        match what {
            "move" => a.shift("A", [0.0, 90.0]),
            "delete" => a.delete("A"),
            _ => {}
        }
        settle(&mut [&mut a, &mut b]);
        let mut o = join(9, true, &mut [&mut a, &mut b]);
        a.sync(true, true, false);
        settle(&mut [&mut a, &mut b, &mut o]);
        a.sync(true, true, true);
        settle(&mut [&mut a, &mut b, &mut o]);
        let before = a.view();
        let done = a.step(false);
        settle(&mut [&mut a, &mut b, &mut o]);
        a.sync(true, true, true);
        settle(&mut [&mut a, &mut b, &mut o]);
        if what == "add" {
            assert_eq!(done, Step::Lost);
            assert_eq!(a.view(), before);
        } else {
            assert_eq!(done, Step::Done, "{what}");
            assert_eq!(a.view(), was, "{what}");
        }
        assert!(b.names().contains(&"B".to_owned()));
        agree(&[&a, &b, &o]);
    }
}

/// One undo is one step: with the newest ones out of reach an older edit keeps its value until
/// its own turn, also after an edit made in between, and comes back by redo.
#[test]
fn an_older_edit_waits_for_its_own_undo() {
    let (mut a, mut b) = pair();
    a.type_in(0, "first");
    a.type_in(1, "second");
    a.put("A", 10.0);
    a.put("B", 200.0);
    settle(&mut [&mut a, &mut b]);
    let mut o = join(9, true, &mut [&mut a, &mut b]);
    a.sync(true, true, false);
    settle(&mut [&mut a, &mut b, &mut o]);
    a.sync(true, true, true);
    settle(&mut [&mut a, &mut b, &mut o]);
    let cells = |p: &Peer| [p.input(0), p.input(1), p.input(2)];
    a.type_in(2, "third");
    settle(&mut [&mut a, &mut b, &mut o]);
    let shapes = a.view();
    let want = [
        (Step::Done, ["first", "second", ""]),
        (Step::Lost, ["first", "second", ""]),
        (Step::Lost, ["first", "second", ""]),
        (Step::Done, ["first", "", ""]),
        (Step::Done, ["", "", ""]),
        (Step::Empty, ["", "", ""]),
    ];
    for (n, (step, left)) in want.into_iter().enumerate() {
        assert_eq!(a.replica.can_undo(), step != Step::Empty, "undo {n}");
        assert_eq!(a.step(false), step, "undo {n}");
        settle(&mut [&mut a, &mut b, &mut o]);
        for p in [&a, &b, &o] {
            assert_eq!(cells(p), left, "undo {n}");
        }
        assert_eq!(a.view(), shapes, "undo {n}");
    }
    for left in [
        ["first", "", ""],
        ["first", "second", ""],
        ["first", "second", "third"],
    ] {
        assert_eq!(a.step(true), Step::Done);
        settle(&mut [&mut a, &mut b, &mut o]);
        for p in [&a, &b, &o] {
            assert_eq!(cells(p), left);
        }
    }
    assert_eq!(a.step(true), Step::Empty);
}

/// While the room is settling, undo still reaches a shape added before the older build came:
/// whoever leads takes it out of the sheet, and redo brings it back.
#[test]
fn an_added_shape_can_be_taken_back_while_the_room_settles() {
    for author_leads in [true, false] {
        let (mut a, mut b) = pair();
        let put = |p: &mut Peer| {
            p.type_in(0, "first");
            p.put("A", 10.0);
        };
        put(if author_leads { &mut a } else { &mut b });
        settle(&mut [&mut a, &mut b]);
        let mut o = join(9, true, &mut [&mut a, &mut b]);
        a.sync(true, true, false);
        settle(&mut [&mut a, &mut b, &mut o]);
        for (redo, left) in [(false, 0), (true, 1)] {
            let author = if author_leads { &mut a } else { &mut b };
            assert_eq!(author.step(redo), Step::Done);
            settle(&mut [&mut a, &mut b, &mut o]);
            for settled in [false, true] {
                a.sync(true, true, settled && redo);
                settle(&mut [&mut a, &mut b, &mut o]);
            }
            for p in [&a, &b, &o] {
                assert_eq!(p.names().len(), left, "redo {redo}, leads {author_leads}");
                assert_eq!(p.input(0), "first");
            }
        }
    }
}

/// Moving one of 200 shapes sends one entry, not the sheet.
#[test]
fn moving_one_of_many_shapes_sends_little() {
    let (mut a, mut b) = pair();
    for i in 0..200 {
        a.put(&format!("S{i}"), f64::from(i) * 5.0);
    }
    settle(&mut [&mut a, &mut b]);
    a.sync(false, true, true);
    settle(&mut [&mut a, &mut b]);
    a.sent = 0;
    a.shift("S100", [30.0, 0.0]);
    settle(&mut [&mut a, &mut b]);
    let open = a.sent;
    a.sync(true, true, false);
    settle(&mut [&mut a, &mut b]);
    a.sync(true, true, true);
    settle(&mut [&mut a, &mut b]);
    a.sent = 0;
    a.shift("S100", [30.0, 0.0]);
    settle(&mut [&mut a, &mut b]);
    println!(
        "one move among 200 shapes: {open} bytes, with an older build {} bytes",
        a.sent
    );
    assert!(open < 4000 && open * 20 < a.sent);
    agree(&[&a, &b]);
}

/// A 1 × 1 PNG.
fn tiny_png() -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
        .unwrap()
}
