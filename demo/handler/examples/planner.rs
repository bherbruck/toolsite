const KIND: &str = "planner";
// Fictional colleagues to assign work to. Negative IDs never match an account.
const TEAMMATES: &[(i64, &str)] = &[
    (-1, "Priya"),
    (-2, "Tomás"),
    (-3, "Jun"),
    (-4, "Amara"),
];
include!("../src/work.rs");

// Projects are subdivisions of a team workspace. Legacy rows belong to "main".
fn valid_extra(doc: &Value, _: &Value, _: &[Value]) -> bool {
    use std::collections::{HashMap, HashSet};
    let mut projects = HashSet::from(["main"]);
    if !doc["projects"].is_null() {
        let Some(list) = doc["projects"].as_array() else {
            return false;
        };
        if list.len() > 23 {
            return false;
        }
        for p in list {
            if !text(&p["name"], 60)
                || !text(&p["id"], 48)
                || !projects.insert(p["id"].as_str().unwrap())
            {
                return false;
            }
            if !p["order"].is_null()
                && !p["order"]
                    .as_array()
                    .is_some_and(|a| a.len() == 4 && (0..4).all(|n| a.contains(&json!(n))))
            {
                return false;
            }
        }
    }
    let mut groups = HashMap::new();
    let mut edges = HashMap::new();
    for r in doc["rows"].as_array().unwrap() {
        let key = r["id"].as_str().unwrap();
        let group = if r["project"].is_null() {
            "main"
        } else {
            r["project"].as_str().unwrap_or("")
        };
        if !projects.contains(group) || (!r["hours"].is_null() && !num(&r["hours"], 1, 10000)) {
            return false;
        }
        if !r["checks"].is_null()
            && !r["checks"].as_array().is_some_and(|a| {
                a.len() <= 30
                    && a.iter().all(|c| {
                        c.as_array().is_some_and(|pair| {
                            pair.len() == 2 && pair[0].is_boolean() && text(&pair[1], 100)
                        })
                    })
            })
        {
            return false;
        }
        groups.insert(key, group);
        let mut deps = HashSet::new();
        if !r["depends"].is_null() {
            let Some(list) = r["depends"].as_array() else {
                return false;
            };
            if list.len() > 20
                || !list
                    .iter()
                    .all(|d| d.as_str().is_some_and(|k| deps.insert(k)))
            {
                return false;
            }
        }
        edges.insert(key, deps);
    }
    // Topological sort without recursion. Every predecessor must be in the same project.
    let mut followers: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut ready = Vec::new();
    for (&key, deps) in &edges {
        if deps.is_empty() {
            ready.push(key);
        }
        for &before in deps {
            if groups.get(before) != groups.get(key) {
                return false;
            }
            followers.entry(before).or_default().push(key);
        }
    }
    let mut count = 0;
    while let Some(key) = ready.pop() {
        count += 1;
        for &after in followers.get(key).into_iter().flatten() {
            let deps = edges.get_mut(after).unwrap();
            deps.remove(key);
            if deps.is_empty() {
                ready.push(after);
            }
        }
    }
    count == edges.len()
}

#[test]
fn project_dependencies() {
    let mut doc = json!({"projects":[{"name":"Pilot","id":"P"}],"rows":[{"id":"a","project":"P"},{"id":"b","project":"P","depends":["a"],"hours":4,"checks":[[false,"Review"]]}]});
    let check = |v: &Value| valid_extra(v, &Value::Null, &[]);
    assert!(check(&doc));
    doc["rows"][0]["depends"] = json!(["b"]);
    assert!(!check(&doc));
    doc["rows"][0]["depends"] = json!([]);
    doc["rows"][0]["project"] = json!("main");
    assert!(!check(&doc));
    doc["rows"][1]["depends"] = json!(["missing"]);
    assert!(!check(&doc));
}
