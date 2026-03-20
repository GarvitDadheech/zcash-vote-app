use std::sync::Mutex;

use state::AppState;

#[macro_export]
macro_rules! tauri_export {
    ($state:ident, $connection:ident, $block:block) => {
        (|| {
            let $state = $state.lock().unwrap();
            let $connection = $state.pool.get()?;
            $block
        })()
        .map_err(|e| e.to_string())
    };
}

pub mod address;
pub mod db;
pub mod download;
#[path = "cash.z.wallet.sdk.rpc.rs"]
pub mod rpc;
pub mod state;
pub mod trees;
pub mod validate;
pub mod vote;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Mutex::new(AppState::default()))
        .invoke_handler(tauri::generate_handler![
            state::set_election,
            state::get_election,
            state::get_election_id,
            state::save_db,
            state::open_db,
            address::get_address,
            db::get_prop,
            validate::validate_key,
            download::http_get,
            download::download_reference_data,
            download::sync,
            vote::get_sync_height,
            vote::get_available_balance,
            vote::vote,
            vote::enqueue_vote,
            vote::fetch_votes,
            trees::compute_roots,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use orchard::vote::calculate_merkle_paths;
    use pasta_curves::Fp;

    #[test]
    fn merkle_path_output_is_stable_across_calls() {
        // This test exercises the vendored Orchard caching added in:
        // `vendor/orchard/src/vote/path.rs`.
        let hashes: Vec<Fp> = (0u64..64u64).map(Fp::from).collect();
        let positions = [0u32, 1u32, 2u32, 10u32];

        let (root_1, paths_1) = calculate_merkle_paths(0, &positions, &hashes);
        let (root_2, paths_2) = calculate_merkle_paths(0, &positions, &hashes);

        assert_eq!(root_1, root_2);
        assert_eq!(paths_1.len(), paths_2.len());
        for (a, b) in paths_1.iter().zip(paths_2.iter()) {
            assert_eq!(a.value, b.value);
            assert_eq!(a.position, b.position);
            assert_eq!(a.path, b.path);
        }
    }
}
