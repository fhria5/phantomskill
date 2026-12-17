//! P1-D: 20-task benchmark fixture with known-relevant skills.
//! Reports precision@1 and top-3 (run with --nocapture to see numbers).
use phantomskill_core::RoutingConfig;
use phantomskill_route::{derive_triggers, route, Candidate, RouteRequest};

#[test]
fn benchmark20_precision_at_1_and_top3() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/benchmark20.json")).unwrap();
    let candidates: Vec<Candidate> = fixture["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let name = c["name"].as_str().unwrap().to_string();
            let description = c["description"].as_str().unwrap().to_string();
            Candidate {
                id: c["id"].as_str().unwrap().to_string(),
                triggers: derive_triggers(&name, &description, &[]),
                name,
                description,
                tags: c["tags"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|t| t.as_str().unwrap().to_string())
                    .collect(),
                negative_triggers: Vec::new(),
                capabilities: Vec::new(),
                est_tokens: 1000,
                metadata_incomplete: false,
                source_repo: "bench".into(),
                overridden: false,
                baselined: false,
                risk_score: Some(0),
                severity: Some("LOW".into()),
                embedding: None,
            }
        })
        .collect();
    let tasks = fixture["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 20, "fixture harus tepat 20 tugas");
    let (mut p1, mut top3) = (0usize, 0usize);
    for t in tasks {
        let task = t["task"].as_str().unwrap();
        let target = t["target"].as_str().unwrap();
        let out = route(
            &candidates,
            &RoutingConfig::default(),
            &RouteRequest {
                task,
                context_hint: None,
                profile: None,
                max_skills: 3,
                token_budget: 6000,
                task_embedding: None,
                learning: &[],
                now_epoch: 0,
                half_life_days: 90,
            },
        );
        assert_eq!(
            out.top_candidates.len(),
            3,
            "top_candidates harus selalu 3 untuk: {task}"
        );
        let ids: Vec<&str> = out.top_candidates.iter().map(|s| s.id.as_str()).collect();
        if ids.first() == Some(&target) {
            p1 += 1;
        } else {
            println!("MISS@1 target={target} got={ids:?} task={task}");
        }
        if ids.contains(&target) {
            top3 += 1;
        }
    }
    println!(
        "benchmark20: precision@1 {p1}/20 = {:.1}%, top-3 {top3}/20 = {:.1}%",
        p1 as f64 * 5.0,
        top3 as f64 * 5.0
    );
    // Lantai regresi fixture (bukan klaim korpus): sinonim/jembatan ID
    // yang rusak akan menjatuhkan angka ini.
    assert!(p1 >= 18, "precision@1 fixture turun: {p1}/20");
    assert!(top3 >= 19, "top-3 fixture turun: {top3}/20");
}
