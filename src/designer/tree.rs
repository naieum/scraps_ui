use super::{DesignPosition, Result, ViewNode};
use crate::document::Action;
use anyhow::{Context, ensure};
use std::collections::{HashMap, HashSet};

pub(super) fn find<'a>(n: &'a ViewNode, key: &str) -> Option<&'a ViewNode> {
    if n.key == key {
        return Some(n);
    }
    n.children.iter().find_map(|c| find(c, key))
}
pub(super) fn find_mut<'a>(n: &'a mut ViewNode, key: &str) -> Option<&'a mut ViewNode> {
    if n.key == key {
        return Some(n);
    }
    n.children.iter_mut().find_map(|c| find_mut(c, key))
}
pub(super) fn parent<'a>(n: &'a ViewNode, key: &str) -> Option<(&'a ViewNode, usize)> {
    if let Some(index) = n.children.iter().position(|child| child.key == key) {
        return Some((n, index));
    }
    n.children.iter().find_map(|c| parent(c, key))
}
pub(super) fn is_container(n: &ViewNode) -> bool {
    matches!(
        n.kind.as_str(),
        "col"
            | "column"
            | "row"
            | "div"
            | "grid"
            | "containers"
            | "base"
            | "scroll"
            | "overlay"
            | "spotlight_card"
            | "tilted_card"
    ) || !n.children.is_empty()
}
pub(super) fn take(root: &mut ViewNode, key: &str) -> Result<ViewNode> {
    let (container, index) =
        parent(root, key).context("cannot remove the root or an unknown node")?;
    let container = container.key.clone();
    Ok(find_mut(root, &container).unwrap().children.remove(index))
}
pub(super) fn paste(
    root: &mut ViewNode,
    target: &str,
    position: DesignPosition,
    node: ViewNode,
) -> Result<()> {
    if position == DesignPosition::Inside {
        let parent = find_mut(root, target).context("missing destination or recursive move")?;
        ensure!(
            is_container(parent),
            "choose a container to nest an element"
        );
        parent.children.push(node);
    } else {
        let (container, index) = parent(root, target)
            .context("cannot place a sibling of the root or an unknown node")?;
        let key = container.key.clone();
        let i = index + usize::from(position == DesignPosition::After);
        find_mut(root, &key).unwrap().children.insert(i, node);
    }
    Ok(())
}
fn collect(n: &ViewNode, used: &mut HashSet<String>, depth: usize) -> Result<()> {
    ensure!(depth < 128, "view depth limit reached");
    ensure!(
        n.key.is_empty() || (!n.key.trim().is_empty() && used.insert(n.key.clone())),
        "empty or duplicate element key {}",
        n.key
    );
    for child in &n.children {
        collect(child, used, depth + 1)?;
    }
    Ok(())
}
/// Assign missing keys only after reserving every user-supplied key, including
/// nodes later in document order. Duplicates get a new key for every child.
pub(super) fn assign(
    root: &mut ViewNode,
    existing: Option<&ViewNode>,
    duplicate: bool,
) -> Result<()> {
    let mut used = HashSet::new();
    if let Some(current) = existing {
        collect(current, &mut used, 0)?;
    }
    if !duplicate {
        collect(root, &mut used, 0)?;
    }
    let mut remap = HashMap::new();
    fn visit(
        n: &mut ViewNode,
        used: &mut HashSet<String>,
        remap: &mut HashMap<String, String>,
        next: &mut usize,
        duplicate: bool,
    ) {
        if duplicate || n.key.is_empty() {
            let key = loop {
                let key = format!("{}-{}", n.kind, *next);
                *next += 1;
                if used.insert(key.clone()) {
                    break key;
                }
            };
            if !n.key.is_empty() {
                remap.insert(n.key.clone(), key.clone());
            }
            n.key = key;
        }
        for c in &mut n.children {
            visit(c, used, remap, next, duplicate)
        }
    }
    visit(root, &mut used, &mut remap, &mut 1, duplicate);
    if !remap.is_empty() {
        relink(root, &remap);
    }
    Ok(())
}
pub(super) fn relink(n: &mut ViewNode, remap: &HashMap<String, String>) {
    if let Some(Action::Reveal { key }) = &mut n.click
        && let Some(new) = remap.get(key)
    {
        key.clone_from(new);
    }
    for c in &mut n.children {
        relink(c, remap)
    }
}
