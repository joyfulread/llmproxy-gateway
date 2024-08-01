use criterion::{criterion_group, criterion_main, Criterion};
use std::collections::{BTreeMap, HashMap};

fn bench_hash_map_found(c: &mut Criterion) {
    let mut map = HashMap::new();
    map.insert("/".to_string(), "root".to_string());
    map.insert("/app".to_string(), "app_dir".to_string());
    map.insert("/auth".to_string(), "auth_service".to_string());
    c.bench_function("bench_hash_map_found", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.get("/");
            });
        });
    });
}

fn bench_hash_map_not_found(c: &mut Criterion) {
    let mut map = HashMap::new();
    map.insert("/".to_string(), "root".to_string());
    map.insert("/app".to_string(), "app_dir".to_string());
    map.insert("/auth".to_string(), "auth_service".to_string());
    c.bench_function("bench_hash_map_miss", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.get("/not_found");
            });
        });
    });
}

fn bench_btree_map_found(c: &mut Criterion) {
    let mut map = BTreeMap::new();
    map.insert("/".to_string(), "root".to_string());
    map.insert("/app".to_string(), "app_dir".to_string());
    map.insert("/auth".to_string(), "auth_service".to_string());
    c.bench_function("bench_btree_map_found", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.get("/");
            });
        });
    });
}

fn bench_btree_map_not_found(c: &mut Criterion) {
    let mut map = BTreeMap::new();
    map.insert("/".to_string(), "root".to_string());
    map.insert("/app".to_string(), "app_dir".to_string());
    map.insert("/auth".to_string(), "auth_service".to_string());
    c.bench_function("bench_btree_map_miss", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.get("/not_found");
            });
        });
    });
}

fn bench_vec_found(c: &mut Criterion) {
    let mut map = Vec::new();
    map.push(("/".to_string(), "root".to_string()));
    map.push(("/app".to_string(), "app_dir".to_string()));
    map.push(("/auth".to_string(), "auth_service".to_string()));
    c.bench_function("bench_vec_found", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.iter().find(|(k, _)| k == "/app");
            });
        });
    });
}

fn bench_vec_not_found(c: &mut Criterion) {
    let mut map = Vec::new();
    map.push(("/".to_string(), "root".to_string()));
    map.push(("/app".to_string(), "app_dir".to_string()));
    map.push(("/auth".to_string(), "auth_service".to_string()));
    c.bench_function("bench_vec_miss", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.iter().find(|(k, _)| k == "/not_found");
            });
        });
    });
}

fn bench_vec_not_found_large(c: &mut Criterion) {
    let mut map = Vec::new();
    map.push(("/".to_string(), "root".to_string()));
    for _ in 0..100 {
        map.push(("/app".to_string(), "app_dir".to_string()));
    }
    map.push(("/auth".to_string(), "auth_service".to_string()));
    c.bench_function("bench_vec_miss_large", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.iter().find(|(k, _)| k == "/not_found");
            });
        });
    });
}

fn bench_vec_binary_search_not_found(c: &mut Criterion) {
    let mut map = Vec::new();
    map.push(("/".to_string(), "root".to_string()));
    map.push(("/app".to_string(), "app_dir".to_string()));
    map.push(("/auth".to_string(), "auth_service".to_string()));
    c.bench_function("bench_vec_binary_search_miss", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.binary_search_by(|(k, _)| k.as_str().cmp("/not_found"))
                    .ok();
            });
        });
    });
}

fn bench_vec_binary_search_not_found_large(c: &mut Criterion) {
    let mut map = Vec::new();
    map.push(("/".to_string(), "root".to_string()));
    for _ in 0..100 {
        map.push(("/app".to_string(), "app_dir".to_string()));
    }
    map.push(("/auth".to_string(), "auth_service".to_string()));
    c.bench_function("bench_vec_binary_search_miss_large", |b| {
        b.iter(|| {
            std::hint::black_box(for _ in 1..=100 {
                map.binary_search_by(|(k, _)| k.as_str().cmp("/not_found"))
                    .ok();
            });
        });
    });
}

criterion_group!(
    benches,
    bench_hash_map_found,
    bench_hash_map_not_found,
    bench_btree_map_found,
    bench_btree_map_not_found,
    bench_vec_found,
    bench_vec_not_found,
    bench_vec_not_found_large,
    bench_vec_binary_search_not_found,
    bench_vec_binary_search_not_found_large
);
criterion_main!(benches);
