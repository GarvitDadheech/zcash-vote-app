use crate::state::AppState;
use anyhow::{Error, Result};
use reqwest::header::CONTENT_TYPE;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{ipc::Channel, State};
use zcash_vote::{
    address::VoteAddress,
    db::{list_notes, load_prop},
    decrypt::{to_fvk, to_sk},
    election::{BALLOT_PK, BALLOT_VK},
    trees::{list_cmxs, list_nf_ranges},
};

use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;

#[tauri::command]
pub fn get_sync_height(state: State<'_, Mutex<AppState>>) -> Result<Option<u32>, String> {
    tauri_export!(state, connection, {
        let height = load_prop(&connection, "height")?.map(|h| h.parse::<u32>().unwrap());
        Ok::<_, Error>(height)
    })
}

#[tauri::command]
pub fn get_available_balance(state: State<'_, Mutex<AppState>>) -> Result<u64, String> {
    tauri_export!(state, connection, {
        let balance = connection.query_row(
            "SELECT SUM(value) FROM notes WHERE spent IS NULL",
            [],
            |r| r.get::<_, Option<u64>>(0),
        )?;
        Ok::<_, Error>(balance.unwrap_or_default())
    })
}

async fn vote_impl<F: Fn(String)>(
    address: String,
    amount: u64,
    progress: F,
    pool: Pool<SqliteConnectionManager>,
    base_urls: Vec<String>,
    key: String,
    scope: orchard::keys::Scope,
    domain: pasta_curves::Fp,
    signature_required: bool,
) -> Result<String, Error> {
    let rng = rand_core::OsRng;
    let vaddress = VoteAddress::decode(&address)?;

    let connection = pool.get()?;
    let fvk = to_fvk(&key)?;
    let sk = to_sk(&key)?;

    let notes = list_notes(&connection, 0, &fvk, scope)?;
    let cmxs = list_cmxs(&connection)?;
    let nfs = list_nf_ranges(&connection)?;

    // Important: the `progress` callback is sync; we just forward messages.
    let ballot = orchard::vote::vote(
        domain,
        signature_required,
        sk,
        &fvk,
        vaddress.0,
        amount,
        &notes,
        &nfs,
        &cmxs,
        rng,
        |m| {
            progress(m);
        },
        &BALLOT_PK,
        &BALLOT_VK,
    )?;

    let client = reqwest::Client::new();
    let mut hash = String::new();
    let mut error = String::new();
    let mut success = false;

    for base_url in base_urls.iter() {
        let url = format!("{}/ballot", base_url);
        let rep = client
            .post(url)
            .header(CONTENT_TYPE, "application/json")
            .json(&ballot)
            .send()
            .await?;
        let s = rep.status().is_success();
        let res = rep.text().await?;
        if s {
            success = true;
        } else {
            tracing::info!("ERROR (transient): {error}");
            error = res;
            continue;
        }

        if hash.is_empty() {
            hash = hex::encode(ballot.data.sighash()?);
            crate::db::store_vote(&connection, &hash, &address, amount)?;
        }
    }

    if !success {
        anyhow::bail!(error);
    }

    Ok(hash)
}

#[tauri::command]
pub fn enqueue_vote(
    address: String,
    amount: u64,
    channel: Channel<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let job_id = rand::random::<u64>().to_string();

    let (pool, base_urls, key, scope, domain, signature_required) = {
        let state = state.lock().unwrap();
        (
            state.pool.clone(),
            state.urls.clone(),
            state.key.clone(),
            state.scope,
            state.election.domain(),
            state.election.signature_required,
        )
    };

    let job_id_for_task = job_id.clone();

    tauri::async_runtime::spawn(async move {
        let progress = |m: String| {
            let _ = channel.send(format!("[{}] {}", job_id_for_task, m));
        };

        let res = vote_impl(
            address,
            amount,
            progress,
            pool,
            base_urls,
            key,
            scope,
            domain,
            signature_required,
        )
        .await;

        match res {
            Ok(hash) => {
                let _ = channel.send(format!("[{}] DONE {}", job_id_for_task, hash));
            }
            Err(e) => {
                let _ = channel.send(format!("[{}] ERROR {}", job_id_for_task, e.to_string()));
            }
        }
    });

    Ok(job_id)
}

#[tauri::command]
pub async fn vote(
    address: String,
    amount: u64,
    channel: Channel<String>,
    state: State<'_, Mutex<AppState>>,
) -> Result<String, String> {
    let r = async {
        let (pool, base_urls, key, scope, domain, signature_required) = {
            let state = state.lock().unwrap();
            (
                state.pool.clone(),
                state.urls.clone(),
                state.key.clone(),
                state.scope,
                state.election.domain(),
                state.election.signature_required,
            )
        };

        vote_impl(
            address,
            amount,
            |m| {
                let _ = channel.send(m);
            },
            pool,
            base_urls,
            key,
            scope,
            domain,
            signature_required,
        )
        .await
    };

    r.await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn fetch_votes(state: State<'_, Mutex<AppState>>) -> Result<Vec<Vote>, String> {
    tauri_export!(state, connection, {
        let mut s = connection
            .prepare("SELECT id_vote, hash, address, amount FROM votes ORDER BY id_vote")?;
        let rows = s.query_map([], |r| {
            Ok((
                r.get::<_, u32>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, u64>(3)?,
            ))
        })?;
        let mut votes = vec![];
        for r in rows {
            let (id_vote, hash, address, amount) = r?;
            votes.push(Vote {
                id: id_vote,
                hash,
                address,
                amount,
            })
        }
        Ok::<_, Error>(votes)
    })
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Vote {
    pub id: u32,
    pub hash: String,
    pub address: String,
    pub amount: u64,
}
