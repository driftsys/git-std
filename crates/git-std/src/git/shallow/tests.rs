use super::boundaries;
use super::graph::{Graph, Problem, check, graph, visible_history, whole};

fn result(w: &str, x: &str, b: &str, filtered: bool, release: Option<&str>) -> Result<(), Problem> {
    let walk = graph(w);
    let excluded = graph(x);
    let history = visible_history(&walk, &excluded, "m");
    check(&walk, &excluded, &graph(b), &history, filtered, release)
}

#[test]
fn a_hidden_parent_outside_the_tag_history_is_incomplete() {
    assert_eq!(
        result("m t s\ns", "t", "s p", false, None),
        Err(Problem::HiddenParent)
    );
}

#[test]
fn a_hidden_parent_in_the_walk_is_incomplete() {
    assert_eq!(
        result("m t s a\ns\na", "t", "s a", false, None),
        Err(Problem::HiddenParent)
    );
}

#[test]
fn a_hidden_parent_that_head_does_not_show_is_incomplete() {
    assert_eq!(
        result("m", "t p\np", "m p", false, None),
        Err(Problem::HiddenParent)
    );
}

#[test]
fn a_tag_boundary_that_hides_a_walk_commit_is_incomplete() {
    assert_eq!(
        result("m t s\ns a\na", "t", "t a", false, None),
        Err(Problem::ExcludedParent)
    );
}

#[test]
fn a_walk_commit_beside_an_open_tag_boundary_is_incomplete() {
    assert_eq!(
        result("m t s\ns a\na", "t", "t missing", false, None),
        Err(Problem::MissingDescent)
    );
}

fn side_from_tag(filtered: bool) -> Result<(), Problem> {
    result(
        "m x s2\nx t\ns2 s1\ns1",
        "t",
        "s1 t\nt p",
        filtered,
        Some("t"),
    )
}

#[test]
fn descent_follows_the_real_parents() {
    assert_eq!(side_from_tag(false), Ok(()));
}

#[test]
fn a_boundary_in_a_filtered_walk_is_incomplete() {
    assert_eq!(side_from_tag(true), Err(Problem::FilteredBoundary));
}

#[test]
fn a_selected_tag_outside_the_visible_history_needs_a_whole_history() {
    assert_eq!(
        result("m r\nr x", "s x\nx", "x h\nh c", false, Some("s")),
        Err(Problem::DisconnectedRelease)
    );
    assert_eq!(
        result("m r\nr x", "s x\nx", "x h\nh c", false, None),
        Ok(())
    );
}

#[test]
fn a_root_in_the_shallow_file_hides_nothing() {
    let batch = b"missingid missing\nm commit 8\ntree a\n\n\n";
    assert_eq!(boundaries(batch).unwrap(), Graph::new());
}

#[test]
fn a_linear_history_cut_below_the_tag_is_complete() {
    assert_eq!(result("m t", "t p\np", "p a", false, Some("t")), Ok(()));
}

#[test]
fn the_full_history_has_no_exemption() {
    assert!(!whole("m\np".lines(), &graph("m p")));
}
