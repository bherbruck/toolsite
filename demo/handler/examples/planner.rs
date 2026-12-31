const KIND: &str = "planner";
// Fictional colleagues to assign work to. Negative IDs never match an account.
const TEAMMATES: &[(i64, &str)] = &[(-1, "Priya"), (-2, "Tomás"), (-3, "Jun"), (-4, "Amara")];
#[cfg(test)]
const SCHEMA: &str = include_str!("../../business/migrations/planner/002_records.sql");
const TABLES: &[&str] = &[
    "task_dependencies",
    "task_checks",
    "tasks",
    "project_lanes",
    "projects",
];
include!("../src/work.rs");

// changes: {projects: {put: [project]}, rows: {put: [task], gone: [task id]}}
// Two people may edit different tasks at once. Editing the same one conflicts.
fn apply(ws: i64, rev: i64, base: i64, changes: &Value) -> ResultOf<()> {
    let (ws, rev, base) = (Integer(ws), Integer(rev), Integer(base));
    if let Some(put) = records(&changes["projects"]["put"])? {
        none("SELECT 1 FROM projects p JOIN json_each(?2) j ON p.id=j.value->>'id' WHERE p.workspace=?1 AND p.rev>?3",
            &[ws.clone(), put.clone(), base.clone()], CONFLICT)?;
        query("INSERT INTO projects(workspace,id,name,position,rev)
            SELECT ?1,value->>'id',value->>'name',value->>'position',?3 FROM json_each(?2) WHERE true
            ON CONFLICT DO UPDATE SET name=excluded.name,position=excluded.position,rev=excluded.rev",
            &[ws.clone(), put.clone(), rev.clone()])?;
        query("DELETE FROM project_lanes WHERE workspace=?1 AND project IN (SELECT value->>'id' FROM json_each(?2))",
            &[ws.clone(), put.clone()])?;
        query("INSERT INTO project_lanes(workspace,project,position,lane)
            SELECT ?1,p.value->>'id',l.key,l.value FROM json_each(?2) p, json_each(p.value,'$.order') l",
            &[ws.clone(), put])?;
        none("SELECT 1 FROM projects p WHERE workspace=?1 AND rev=?2 AND
            (SELECT count(*) FROM project_lanes l WHERE l.workspace=p.workspace AND l.project=p.id)<>4",
            &[ws.clone(), rev.clone()], INVALID)?;
    }
    let put = records(&changes["rows"]["put"])?;
    if let Some(put) = &put {
        none("SELECT 1 FROM tasks t JOIN json_each(?2) j ON t.id=j.value->>'id' WHERE t.workspace=?1 AND t.rev>?3",
            &[ws.clone(), put.clone(), base.clone()], CONFLICT)?;
        none("SELECT 1 FROM json_each(?) WHERE json_array_length(value,'$.checks')>30 OR json_array_length(value,'$.depends')>20",
            std::slice::from_ref(put), INVALID)?;
    }
    if let Some(gone) = records(&changes["rows"]["gone"])? {
        none("SELECT 1 FROM tasks WHERE workspace=?1 AND id IN (SELECT value FROM json_each(?2)) AND rev>?3",
            &[ws.clone(), gone.clone(), base], CONFLICT)?;
        query("UPDATE tasks SET rev=?3,deleted=deleted OR id IN (SELECT value FROM json_each(?2))
            WHERE workspace=?1 AND (id IN (SELECT value FROM json_each(?2)) OR id IN
            (SELECT task FROM task_dependencies WHERE workspace=?1 AND needs IN (SELECT value FROM json_each(?2))))",
            &[ws.clone(), gone.clone(), rev.clone()])?;
        query("DELETE FROM task_dependencies WHERE workspace=?1 AND
            (task IN (SELECT value FROM json_each(?2)) OR needs IN (SELECT value FROM json_each(?2)))",
            &[ws.clone(), gone.clone()])?;
        query("DELETE FROM task_checks WHERE workspace=?1 AND task IN (SELECT value FROM json_each(?2))",
            &[ws.clone(), gone])?;
    }
    let Some(put) = put else { return Ok(()) };
    query("INSERT INTO tasks(workspace,id,project,title,note,start_date,end_date,lane,priority,owner,hours,position,rev)
        SELECT ?1,value->>'id',value->>'project',value->>'title',value->>'note',value->>'date',value->>'end',
            value->>'lane',value->>'priority',value->>'owner',value->>'hours',value->>'position',?3
        FROM json_each(?2) WHERE true
        ON CONFLICT DO UPDATE SET project=excluded.project,title=excluded.title,note=excluded.note,
            start_date=excluded.start_date,end_date=excluded.end_date,lane=excluded.lane,priority=excluded.priority,
            owner=excluded.owner,hours=excluded.hours,position=excluded.position,rev=excluded.rev,deleted=0",
        &[ws.clone(), put.clone(), rev.clone()])?;
    for table in ["task_checks", "task_dependencies"] {
        query(&format!("DELETE FROM {table} WHERE workspace=?1 AND task IN (SELECT value->>'id' FROM json_each(?2))"),
            &[ws.clone(), put.clone()])?;
    }
    query("INSERT INTO task_checks(workspace,task,position,done,label)
        SELECT ?1,t.value->>'id',c.key,c.value->>0,c.value->>1 FROM json_each(?2) t, json_each(t.value,'$.checks') c",
        &[ws.clone(), put.clone()])?;
    query("INSERT INTO task_dependencies(workspace,task,needs)
        SELECT ?1,t.value->>'id',d.value FROM json_each(?2) t, json_each(t.value,'$.depends') d",
        &[ws.clone(), put])?;
    none("SELECT 1 FROM tasks t WHERE workspace=?1 AND rev=?2 AND owner IS NOT NULL AND owner NOT BETWEEN -?3 AND -1
        AND NOT EXISTS (SELECT 1 FROM members m WHERE m.workspace=t.workspace AND m.id=t.owner)",
        &[ws.clone(), rev.clone(), Integer(TEAMMATES.len() as i64)], INVALID)?;
    none("SELECT 1 FROM task_dependencies d JOIN tasks a ON a.workspace=d.workspace AND a.id=d.task
        JOIN tasks b ON b.workspace=d.workspace AND b.id=d.needs
        WHERE d.workspace=? AND (a.project<>b.project OR b.deleted)",
        std::slice::from_ref(&ws), (400, "A task can only depend on tasks in the same project."))?;
    none("WITH RECURSIVE up(start,task) AS (
        SELECT d.task,d.needs FROM task_dependencies d JOIN tasks t ON t.workspace=d.workspace AND t.id=d.task
            WHERE d.workspace=?1 AND t.rev=?2
        UNION SELECT up.start,d.needs FROM up JOIN task_dependencies d ON d.workspace=?1 AND d.task=up.task)
        SELECT 1 FROM up WHERE start=task LIMIT 1",
        &[ws, rev], (400, "This would create a circular dependency. Choose different tasks."))
}

fn project_list(ws: i64, since: i64) -> ResultOf<String> {
    one("SELECT json_group_array(json_object('id',id,'name',name,'position',position,'order',
        json((SELECT json_group_array(lane ORDER BY position) FROM project_lanes l WHERE l.workspace=p.workspace AND l.project=p.id)))
        ORDER BY position,id) FROM projects p WHERE workspace=? AND rev>?",
        &[Integer(ws), Integer(since)])
}
fn task_list(ws: i64, since: i64, project: Option<&str>) -> ResultOf<String> {
    one("SELECT json_group_array(json_object('id',id,'project',project,'title',title,'note',note,
        'date',start_date,'end',end_date,'lane',lane,'priority',priority,'owner',owner,'hours',hours,'position',position,
        'checks',json((SELECT json_group_array(json_array(json(iif(done,'true','false')),label) ORDER BY position)
            FROM task_checks c WHERE c.workspace=t.workspace AND c.task=t.id)),
        'depends',json((SELECT json_group_array(needs) FROM task_dependencies d WHERE d.workspace=t.workspace AND d.task=t.id)))
        ORDER BY position,id) FROM tasks t WHERE workspace=?1 AND rev>?2 AND NOT deleted AND (?3 IS NULL OR project=?3)",
        &[Integer(ws), Integer(since), project.map_or(db::Value::Null, txt)])
}
fn export(ws: i64, since: i64) -> ResultOf<String> {
    let gone = one("SELECT json_group_array(id) FROM tasks WHERE workspace=?1 AND ?2>0 AND rev>?2 AND deleted",
        &[Integer(ws), Integer(since)])?;
    Ok(format!(
        "{{\"projects\":{},\"rows\":{},\"gone\":{gone}}}",
        project_list(ws, since)?,
        task_list(ws, since, None)?
    ))
}
fn report(ws: i64, args: &Value) -> ResultOf<String> {
    Ok(format!(
        "\"projects\":{},\"tasks\":{}",
        project_list(ws, 0)?,
        task_list(ws, 0, args["project"].as_str())?
    ))
}

#[cfg(test)]
fn task(id: &str, project: &str, depends: &[&str]) -> Value {
    json!({"id":id,"project":project,"title":id,"note":"","date":"2026-03-02","end":"2026-03-04","lane":0,
        "priority":1,"owner":null,"hours":4,"position":1.5,"checks":[[true,"Draft"],[false,"Review"]],"depends":depends})
}
#[cfg(test)]
fn sample() -> Value {
    json!({"projects":{"put":[
            {"id":"main","name":"Launch","position":1,"order":[0,1,2,3]},
            {"id":"P","name":"Pilot","position":2,"order":[3,1,0,2]}]},
        "rows":{"put":[task("a","P",&[]),task("b","P",&["a"]),task("c","main",&[])]}})
}

#[cfg(test)]
mod planning {
    use super::{harness::*, *};
    fn put(rows: Value) -> Value {
        json!({"rows":{"put":rows}})
    }

    #[test]
    fn a_task_survives_the_round_trip_through_its_tables() {
        let s = seed("ann", sample()).unwrap();
        assert_eq!(s["data"]["rows"][0], sample()["rows"]["put"][0]);
        assert_eq!(s["data"]["projects"][1]["order"], json!([3, 1, 0, 2]));
        assert_eq!((count("tasks"), count("task_checks"), count("task_dependencies")), (3, 6, 1));
    }

    #[test]
    fn dependencies_stay_in_one_project_and_never_loop() {
        let s = seed("ann", sample()).unwrap();
        for bad in [
            task("a", "P", &["b"]),
            task("a", "P", &["a"]),
            task("a", "P", &["missing"]),
            task("a", "P", &["c"]),
            task("a", "main", &[]),
            task("a", "nowhere", &[]),
        ] {
            assert_eq!(save("ann", &s, put(json!([bad]))).unwrap_err().0, 400, "{bad}");
        }
        save("ann", &s, put(json!([task("d", "P", &["a", "b"])]))).unwrap();
    }

    #[test]
    fn bad_fields_are_refused() {
        let s = seed("ann", sample()).unwrap();
        for (field, value) in [
            ("title", json!(" ")),
            ("title", json!("x".repeat(101))),
            ("date", json!("2026-02-30")),
            ("end", json!("2026-03-01")),
            ("lane", json!(4)),
            ("lane", json!(1.5)),
            ("owner", json!(99)),
            ("owner", json!(-9)),
            ("hours", json!(0)),
            ("note", Value::Null),
            ("checks", json!([[false, ""]])),
        ] {
            let mut row = task("a", "P", &[]);
            row[field] = value.clone();
            assert_eq!(save("ann", &s, put(json!([row]))).unwrap_err().0, 400, "{field} {value}");
        }
        assert_eq!(state("ann")["data"], s["data"]);
    }

    #[test]
    fn an_edit_returns_only_what_changed_and_the_same_task_conflicts() {
        let s = seed("ann", sample()).unwrap();
        let first = save("ann", &s, put(json!([task("a", "P", &[])]))).unwrap();
        assert_eq!(first["full"], false);
        assert_eq!(first["data"]["rows"].as_array().unwrap().len(), 1);
        // From the same starting point, another task is fine and this one is not.
        let second = save("ann", &s, put(json!([task("c", "main", &[])]))).unwrap();
        assert_eq!(second["data"]["rows"].as_array().unwrap().len(), 2);
        assert_eq!(save("ann", &s, put(json!([task("a", "P", &[])]))).unwrap_err(), CONFLICT);
    }

    #[test]
    fn deleting_a_task_unlinks_its_followers_and_can_be_undone() {
        let s = seed("ann", sample()).unwrap();
        let cut = save("ann", &s, json!({"rows":{"gone":["a"]}})).unwrap();
        assert_eq!(cut["data"]["gone"], json!(["a"]));
        assert_eq!(cut["data"]["rows"][0]["depends"], json!([]));
        let back = put(json!([task("a", "P", &[]), task("b", "P", &["a"])]));
        save("ann", &cut, back).unwrap();
        assert_eq!(state("ann")["data"], s["data"]);
    }
}
