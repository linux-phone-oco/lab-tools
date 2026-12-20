//! Group membership and a user's primary group, read from the text of /etc/group and /etc/passwd.

/// Is `user` in `group`: named in its member list in /etc/group, or with the group as primary gid in /etc/passwd?
/// `None` when the group is not there; an empty user is in no group.
pub fn group_has_member(
    etc_group: &str,
    etc_passwd: &str,
    group: &str,
    user: &str,
) -> Option<bool> {
    for line in etc_group.lines() {
        let mut f = line.split(':');
        if f.next() == Some(group) {
            if user.is_empty() {
                return Some(false);
            }
            let gid = f.nth(1).unwrap_or("");
            let members = f.next().unwrap_or("");
            let primary = etc_passwd.lines().any(|p| {
                let p: Vec<&str> = p.split(':').collect();
                p.first() == Some(&user) && p.get(3).is_some_and(|g| !gid.is_empty() && *g == gid)
            });
            return Some(primary || members.split(',').any(|m| m == user));
        }
    }
    None
}

/// The name of `user`'s primary group: the fourth field of its /etc/passwd line is the gid, /etc/group names it.
/// None when the user, or the group of that gid, is not there (or the user is empty).
pub fn primary_group(etc_group: &str, etc_passwd: &str, user: &str) -> Option<String> {
    if user.is_empty() {
        return None;
    }
    let gid = etc_passwd.lines().find_map(|p| {
        let f: Vec<&str> = p.split(':').collect();
        (f.first() == Some(&user)).then(|| f.get(3).copied().unwrap_or(""))
    })?;
    if gid.is_empty() {
        return None;
    }
    etc_group.lines().find_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        (f.get(2) == Some(&gid)).then(|| f.first().map(|n| n.to_string()))?
    })
}

#[cfg(test)]
mod tests {
    use super::group_has_member as has;
    use super::primary_group;

    const G: &str = "users:x:982:alice,mll\nusers2:x:983:bob\nempty:x:984:\n";
    const P: &str = "carol:x:1001:982::/home/carol:/bin/sh\n";

    #[test]
    fn membership_by_list_by_primary_gid_and_never_by_prefix_or_empty() {
        assert_eq!(has(G, P, "users", "mll"), Some(true));
        assert_eq!(has(G, P, "users", "bob"), Some(false));
        assert_eq!(has(G, P, "users", "carol"), Some(true));
        assert_eq!(has(G, P, "users", ""), Some(false));
        assert_eq!(has(G, P, "empty", ""), Some(false));
        assert_eq!(has(G, P, "empty", "mll"), Some(false));
        assert_eq!(has(G, P, "nope", "mll"), None);
    }

    #[test]
    fn the_primary_group_is_named_by_the_gid_in_passwd() {
        let g = "users:x:982:\nlab:x:1001:carol\n";
        let p = "carol:x:1001:1001::/home/carol:/bin/sh\nbob:x:1002:982::/h:/bin/sh\n";
        assert_eq!(primary_group(g, p, "carol").as_deref(), Some("lab"));
        assert_eq!(primary_group(g, p, "bob").as_deref(), Some("users"));
        assert_eq!(primary_group(g, p, "nobody"), None);
        assert_eq!(primary_group(g, p, ""), None);
        assert_eq!(primary_group("", p, "carol"), None);
    }
}
