use super::{Frame, Rows};

#[test]
fn commits_at_most_one_hit_and_only_after_a_pass() {
    let mut frame = Frame::new(1, 23);
    frame.declare("depth");
    // Hit outside a fresh random attempt (edge, replay or shrinking).
    frame.hit("depth");
    frame.start();
    frame.hit("depth");
    frame.end(false);
    frame.start();
    frame.hit("other property label");
    frame.end(true);
    frame.start();
    for _ in 0..100 {
        frame.hit("depth");
    }
    frame.end(true);
    frame.start();
    frame.hit("depth");
    // An interrupted trial also has no passing case to commit.
    let mut rows = Rows::new();
    frame.finish(&mut rows);
    assert_eq!(rows[&(23, "depth".into())], [1, 2]);
}
