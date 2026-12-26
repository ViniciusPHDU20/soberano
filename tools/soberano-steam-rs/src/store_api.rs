//! Native Zero-CEF Steam Store API (144k+ catalog explorer, Top Sellers BR,
//! Live Concurrent Charts, Coming Soon, Full App Details with Screenshots/Trailers/
//! Editions/DLCs/Requirements, Steam News, Global Achievements, ProtonDB & CDN Art Cache).

use crate::cm::ensure_cache_dir;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreSection {
    Explore,
    Specials,
    TopSellers,
    MostPlayed,
    ComingSoon,
    FreeToPlay,
    Wishlist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreSort {
    Relevance,
    Reviews,
    Newest,
    PriceAsc,
    PriceDesc,
}

impl StoreSort {
    pub fn steam_param(self) -> &'static str {
        match self {
            StoreSort::Relevance => "",
            StoreSort::Reviews => "Reviews_DESC",
            StoreSort::Newest => "Released_DESC",
            StoreSort::PriceAsc => "Price_ASC",
            StoreSort::PriceDesc => "Price_DESC",
        }
    }
}

#[derive(Debug, Clone)]
pub struct StoreBrowseQuery {
    pub section: StoreSection,
    pub term: String,
    pub specials_only: bool,
    pub linux_only: bool,
    pub free_only: bool,
    pub max_price_brl: Option<u32>,
    pub tag_id: Option<u32>,
    pub sort: StoreSort,
    pub start: u32,
    pub count: u32,
    pub wishlist_ids: Vec<u32>,
}

impl Default for StoreBrowseQuery {
    fn default() -> Self {
        Self {
            section: StoreSection::Explore,
            term: String::new(),
            specials_only: false,
            linux_only: false,
            free_only: false,
            max_price_brl: None,
            tag_id: None,
            sort: StoreSort::Relevance,
            start: 0,
            count: 24,
            wishlist_ids: Vec::new(),
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StoreCard {
    pub app_id: u32,
    pub name: String,
    pub discount_percent: u32,
    pub price_text: String,
    pub original_price_text: String,
    pub is_free: bool,
    pub image_url: String,
    pub windows: bool,
    pub linux: bool,
    pub review_label: String,
    pub review_percent: Option<u32>,
    pub review_count: u64,
    pub concurrent_players: Option<u32>,
    pub peak_players: Option<u32>,
    pub short_description: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StoreCatalogPage {
    pub cards: Vec<StoreCard>,
    pub total_count: u64,
    pub start: u32,
    pub has_more: bool,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct StoreTag {
    pub tag_id: u32,
    pub name: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StoreScreenshot {
    pub id: u32,
    pub thumb_url: String,
    pub full_url: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StoreTrailer {
    pub id: u64,
    pub name: String,
    pub thumbnail_url: String,
    pub stream_url: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StoreEdition {
    pub package_id: u64,
    pub label: String,
    pub discount_text: String,
    pub price_text: String,
    pub is_free: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct HighlightAchievement {
    pub name: String,
    pub icon_url: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StoreAppDetails {
    pub app_id: u32,
    pub name: String,
    pub short_description: String,
    pub about_text: String,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub genres: Vec<String>,
    pub categories: Vec<String>,
    pub price_text: String,
    pub original_price_text: String,
    pub discount_percent: u32,
    pub is_free: bool,
    pub header_url: String,
    pub linux: bool,
    pub windows: bool,
    pub release_date: String,
    pub metacritic: Option<u32>,
    pub recommendations_total: Option<u64>,
    pub review_label: String,
    pub review_percent: Option<u32>,
    pub review_count: u64,
    pub current_players: Option<u32>,
    pub screenshots: Vec<StoreScreenshot>,
    pub trailers: Vec<StoreTrailer>,
    pub editions: Vec<StoreEdition>,
    pub dlc_ids: Vec<u32>,
    pub pc_min_req: String,
    pub pc_rec_req: String,
    pub linux_min_req: String,
    pub achievements_total: u32,
    pub highlighted_achievements: Vec<HighlightAchievement>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AppNewsItem {
    pub title: String,
    pub author: String,
    pub feed_label: String,
    pub date_unix: u64,
    pub excerpt: String,
    pub full_text: String,
    pub url: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct GlobalAchievement {
    pub api_name: String,
    pub display_name: String,
    pub percent: f64,
}

#[derive(Debug, Clone)]
pub struct ProtonDbSummary {
    pub tier: String,
    pub total_reports: u32,
}

impl ProtonDbSummary {
    pub fn display_label(&self) -> String {
        let tier_pt = match self.tier.to_ascii_lowercase().as_str() {
            "platinum" => "ProtonDB: Platina",
            "gold" => "ProtonDB: Ouro",
            "silver" => "ProtonDB: Prata",
            "bronze" => "ProtonDB: Bronze",
            "borked" => "ProtonDB: Quebrado",
            "native" => "ProtonDB: Nativo",
            _ => "ProtonDB: Sem dados",
        };
        if self.total_reports > 0 {
            format!("{tier_pt} ({})", self.total_reports)
        } else {
            tier_pt.to_string()
        }
    }
}

pub fn build_http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("SoberanoSteam/0.3 (Linux; Wayland; Rust)")
        .timeout(Duration::from_secs(14))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub fn format_brl_cents(cents: u64) -> String {
    if cents == 0 {
        return "Gratuito".to_string();
    }
    let reais = cents / 100;
    let c = cents % 100;
    format!("R$ {reais},{c:02}")
}

pub fn format_count_pt(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push('.');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

pub fn format_unix_date(ts: u64) -> String {
    if ts == 0 {
        return "Data desconhecida".to_string();
    }
    let t = ts as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    let ptr = unsafe { libc::localtime_r(&t, &mut tm) };
    if ptr.is_null() {
        return format!("{ts}");
    }
    format!(
        "{:02}/{:02}/{:04}",
        tm.tm_mday,
        tm.tm_mon + 1,
        tm.tm_year + 1900
    )
}

/// Converts Steam HTML / BBCode descriptions and system requirements into clean readable plain text.
pub fn strip_html_to_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != b'>' {
                end += 1;
            }
            if end < bytes.len() {
                let tag = input[start..end].trim().to_ascii_lowercase();
                if tag.starts_with("br")
                    || tag == "/p"
                    || tag == "/div"
                    || tag == "/li"
                    || tag == "/h1"
                    || tag == "/h2"
                    || tag == "/h3"
                    || tag == "/tr"
                {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                } else if tag == "p" || tag.starts_with("h1") || tag.starts_with("h2") || tag.starts_with("h3") {
                    if !out.is_empty() && !out.ends_with("\n\n") {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push('\n');
                    }
                } else if tag == "li" || tag.starts_with("li ") {
                    if !out.is_empty() && !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str("• ");
                }
                i = end + 1;
                continue;
            }
        }
        // Strip Steam BBCode tags such as [img]...[/img], [url=...], [b], [h2], [*]
        if bytes[i] == b'[' {
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != b']' && end - start < 96 {
                end += 1;
            }
            if end < bytes.len() && bytes[end] == b']' {
                let btag = input[start..end].trim().to_ascii_lowercase();
                let is_bb = btag == "*"
                    || btag.starts_with('/')
                    || btag.starts_with("url")
                    || btag.starts_with("img")
                    || btag.starts_with("h1")
                    || btag.starts_with("h2")
                    || btag.starts_with("h3")
                    || btag.starts_with("list")
                    || btag.starts_with("olist")
                    || btag.starts_with("quote")
                    || btag.starts_with("code")
                    || btag.starts_with("spoiler")
                    || matches!(btag.as_str(), "b" | "i" | "u" | "strike" | "hr" | "p");
                if is_bb {
                    if btag == "*" {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push_str("• ");
                    } else if btag.starts_with("/h") || btag == "/p" || btag == "hr" {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    i = end + 1;
                    continue;
                }
            }
        }
        if bytes[i] == b'&' {
            let rest = &input[i..];
            if let Some(semi) = rest.find(';') {
                if semi <= 10 {
                    let ent = &rest[1..semi];
                    let decoded = match ent {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" | "#39" | "#x27" => Some('\''),
                        "nbsp" => Some(' '),
                        "ndash" => Some('–'),
                        "mdash" => Some('—'),
                        "trade" => Some('™'),
                        "reg" => Some('®'),
                        "copy" => Some('©'),
                        _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                            u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                        }
                        _ if ent.starts_with('#') => {
                            ent[1..].parse::<u32>().ok().and_then(char::from_u32)
                        }
                        _ => None,
                    };
                    if let Some(ch) = decoded {
                        out.push(ch);
                        i += semi + 1;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    // Remove Steam image placeholder lines like {STEAM_CLAN_IMAGE}/...
    let mut clean_lines: Vec<String> = Vec::new();
    let mut prev_blank = false;
    for raw_line in out.lines() {
        let trimmed = raw_line.trim();
        if trimmed.contains("{STEAM_CLAN_IMAGE}") || trimmed.starts_with("https://clan.") {
            continue;
        }
        if trimmed.is_empty() {
            if !prev_blank && !clean_lines.is_empty() {
                clean_lines.push(String::new());
                prev_blank = true;
            }
        } else {
            clean_lines.push(trimmed.to_string());
            prev_blank = false;
        }
    }
    clean_lines.join("\n").trim().to_string()
}

/// Extracts unique `data-ds-appid="12345"` identifiers from Steam's infinite search response.
pub fn extract_search_appids(html: &str) -> Vec<u32> {
    let needle = "data-ds-appid=\"";
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    let mut pos = 0usize;
    while let Some(rel) = html[pos..].find(needle) {
        let start = pos + rel + needle.len();
        if let Some(end_rel) = html[start..].find('"') {
            let chunk = &html[start..start + end_rel];
            // Bundles can have comma-separated IDs; take the first valid integer.
            if let Some(first) = chunk.split(',').next() {
                if let Ok(aid) = first.trim().parse::<u32>() {
                    if aid > 0 && seen.insert(aid) {
                        ids.push(aid);
                    }
                }
            }
            pos = start + end_rel + 1;
        } else {
            break;
        }
    }
    ids
}

fn build_asset_url(item: &serde_json::Value, app_id: u32) -> String {
    if let Some(assets) = item.get("assets") {
        if let Some(fmt) = assets.get("asset_url_format").and_then(|x| x.as_str()) {
            let fname = assets
                .get("header")
                .or_else(|| assets.get("main_capsule"))
                .or_else(|| assets.get("small_capsule"))
                .and_then(|x| x.as_str());
            if let Some(f) = fname {
                let rel = fmt.replace("${FILENAME}", f);
                return format!("https://shared.fastly.steamstatic.com/store_item_assets/{rel}");
            }
        }
    }
    format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg")
}

fn parse_store_browse_item(item: &serde_json::Value) -> Option<StoreCard> {
    let app_id = item
        .get("appid")
        .or_else(|| item.get("id"))
        .and_then(|x| x.as_u64())? as u32;
    if app_id == 0 {
        return None;
    }
    let name = item
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or("Steam App")
        .to_string();
    let is_free = item.get("is_free").and_then(|x| x.as_bool()).unwrap_or(false);
    let bpo = item.get("best_purchase_option");
    let discount_percent = bpo
        .and_then(|p| p.get("discount_pct"))
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as u32;
    let price_text = if is_free {
        "Gratuito".to_string()
    } else if let Some(fp) = bpo
        .and_then(|p| p.get("formatted_final_price"))
        .and_then(|x| x.as_str())
    {
        fp.to_string()
    } else if item
        .pointer("/release/is_coming_soon")
        .and_then(|x| x.as_bool())
        .unwrap_or(false)
    {
        "Em breve".to_string()
    } else {
        "Ver página".to_string()
    };
    let original_price_text = if discount_percent > 0 {
        bpo.and_then(|p| p.get("formatted_original_price"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    let rev = item
        .pointer("/reviews/summary_filtered")
        .or_else(|| item.pointer("/reviews/summary_unfiltered"));
    let review_label = rev
        .and_then(|r| r.get("review_score_label"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let review_percent = rev
        .and_then(|r| r.get("percent_positive"))
        .and_then(|x| x.as_u64())
        .map(|x| x as u32);
    let review_count = rev
        .and_then(|r| r.get("review_count"))
        .and_then(|x| x.as_u64())
        .unwrap_or(0);
    let platforms = item.get("platforms");
    let windows = platforms
        .and_then(|p| p.get("windows"))
        .and_then(|x| x.as_bool())
        .unwrap_or(true);
    let linux = platforms
        .and_then(|p| p.get("steamos_linux"))
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let short_description = item
        .pointer("/basic_info/short_description")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();

    Some(StoreCard {
        app_id,
        name,
        discount_percent,
        price_text,
        original_price_text,
        is_free,
        image_url: build_asset_url(item, app_id),
        windows,
        linux,
        review_label,
        review_percent,
        review_count,
        concurrent_players: None,
        peak_players: None,
        short_description,
    })
}

/// Hydrates up to 40 AppIDs in a single structured JSON request via `IStoreBrowseService/GetItems/v1`.
pub async fn fetch_store_items_batch(
    http: &reqwest::Client,
    app_ids: &[u32],
) -> Result<Vec<StoreCard>, String> {
    if app_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ids_json: Vec<serde_json::Value> = app_ids
        .iter()
        .take(40)
        .map(|&a| serde_json::json!({ "appid": a }))
        .collect();
    let payload = serde_json::json!({
        "ids": ids_json,
        "context": { "language": "brazilian", "country_code": "BR", "steam_realm": 1 },
        "data_request": {
            "include_basic_info": true,
            "include_assets": true,
            "include_reviews": true,
            "include_platforms": true,
            "include_release": true
        }
    });
    let v: serde_json::Value = http
        .get("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/")
        .query(&[("input_json", payload.to_string())])
        .send()
        .await
        .map_err(|e| format!("StoreBrowse: {e}"))?
        .error_for_status()
        .map_err(|e| format!("StoreBrowse HTTP: {e}"))?
        .json()
        .await
        .map_err(|e| format!("StoreBrowse JSON: {e}"))?;

    let mut by_id: HashMap<u32, StoreCard> = HashMap::new();
    if let Some(items) = v.pointer("/response/store_items").and_then(|x| x.as_array()) {
        for it in items {
            if let Some(card) = parse_store_browse_item(it) {
                by_id.insert(card.app_id, card);
            }
        }
    }
    // Preserve caller ordering!
    let mut ordered = Vec::new();
    for &aid in app_ids {
        if let Some(c) = by_id.remove(&aid) {
            ordered.push(c);
        }
    }
    Ok(ordered)
}

/// Full native Steam Store Explorer: supports all 144,000+ games, pagination,
/// Specials, Top Sellers BR, Live Concurrent Charts, Coming Soon, Free-to-Play,
/// Wishlist hydration, Linux filter, BRL max price cap, 430 tags, and sorting.
pub async fn browse_store_catalog(
    http: &reqwest::Client,
    q: &StoreBrowseQuery,
) -> Result<StoreCatalogPage, String> {
    let count = q.count.clamp(6, 36);
    let has_extra_filters = !q.term.trim().is_empty()
        || q.specials_only
        || q.linux_only
        || q.free_only
        || q.max_price_brl.is_some()
        || q.tag_id.is_some()
        || q.sort != StoreSort::Relevance;

    // 1. Wishlist mode
    if q.section == StoreSection::Wishlist {
        let total = q.wishlist_ids.len() as u64;
        let slice: Vec<u32> = q
            .wishlist_ids
            .iter()
            .skip(q.start as usize)
            .take(count as usize)
            .copied()
            .collect();
        let cards = fetch_store_items_batch(http, &slice).await?;
        let has_more = (q.start as u64 + cards.len() as u64) < total;
        return Ok(StoreCatalogPage {
            cards,
            total_count: total,
            start: q.start,
            has_more,
            label: "Lista de Desejos".to_string(),
        });
    }

    // 2. Top Sellers Brazil (pure JSON)
    if q.section == StoreSection::TopSellers && !has_extra_filters {
        let payload = serde_json::json!({
            "country_code": "BR",
            "start_index": q.start,
            "page_count": count,
            "context": { "language": "brazilian", "country_code": "BR", "steam_realm": 1 },
            "data_request": {
                "include_basic_info": true,
                "include_assets": true,
                "include_reviews": true,
                "include_platforms": true
            }
        });
        let v: serde_json::Value = http
            .get("https://api.steampowered.com/IStoreTopSellersService/GetWeeklyTopSellers/v1/")
            .query(&[("input_json", payload.to_string())])
            .send()
            .await
            .map_err(|e| format!("TopSellers: {e}"))?
            .error_for_status()
            .map_err(|e| format!("TopSellers HTTP: {e}"))?
            .json()
            .await
            .map_err(|e| format!("TopSellers JSON: {e}"))?;
        let mut cards = Vec::new();
        if let Some(ranks) = v.pointer("/response/ranks").and_then(|x| x.as_array()) {
            for r in ranks {
                if let Some(it) = r.get("item") {
                    if let Some(card) = parse_store_browse_item(it) {
                        cards.push(card);
                    }
                }
            }
        }
        let has_more = cards.len() as u32 >= count && q.start + count < 100;
        return Ok(StoreCatalogPage {
            cards,
            total_count: 100,
            start: q.start,
            has_more,
            label: "Mais Vendidos no Brasil".to_string(),
        });
    }

    // 3. Most Played Live (Top 100 concurrent players right now!)
    if q.section == StoreSection::MostPlayed && !has_extra_filters {
        let v: serde_json::Value = http
            .get("https://api.steampowered.com/ISteamChartsService/GetGamesByConcurrentPlayers/v1/")
            .send()
            .await
            .map_err(|e| format!("Charts: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Charts HTTP: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Charts JSON: {e}"))?;
        let ranks = v
            .pointer("/response/ranks")
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();
        let total = ranks.len() as u64;
        let mut slice_ids = Vec::new();
        let mut live_map: HashMap<u32, (u32, u32)> = HashMap::new();
        for r in ranks.iter().skip(q.start as usize).take(count as usize) {
            if let Some(aid) = r.get("appid").and_then(|x| x.as_u64()) {
                let id = aid as u32;
                let cur = r.get("concurrent_in_game").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                let pk = r.get("peak_in_game").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                slice_ids.push(id);
                live_map.insert(id, (cur, pk));
            }
        }
        let mut cards = fetch_store_items_batch(http, &slice_ids).await?;
        for c in &mut cards {
            if let Some(&(cur, pk)) = live_map.get(&c.app_id) {
                c.concurrent_players = Some(cur);
                c.peak_players = Some(pk);
            }
        }
        let has_more = (q.start as u64 + slice_ids.len() as u64) < total;
        return Ok(StoreCatalogPage {
            cards,
            total_count: total,
            start: q.start,
            has_more,
            label: "Top 100 Mais Jogados Agora".to_string(),
        });
    }

    // 4. Coming Soon (IStoreQueryService pure JSON)
    if q.section == StoreSection::ComingSoon && !has_extra_filters {
        let payload = serde_json::json!({
            "query": {
                "start": q.start,
                "count": count,
                "sort": 10,
                "filters": {
                    "coming_soon_only": true,
                    "type_filters": { "include_games": true }
                }
            },
            "context": { "language": "brazilian", "country_code": "BR", "steam_realm": 1 },
            "data_request": {
                "include_basic_info": true,
                "include_assets": true,
                "include_reviews": true,
                "include_platforms": true,
                "include_release": true
            }
        });
        let v: serde_json::Value = http
            .get("https://api.steampowered.com/IStoreQueryService/Query/v1/")
            .query(&[("input_json", payload.to_string())])
            .send()
            .await
            .map_err(|e| format!("ComingSoon: {e}"))?
            .error_for_status()
            .map_err(|e| format!("ComingSoon HTTP: {e}"))?
            .json()
            .await
            .map_err(|e| format!("ComingSoon JSON: {e}"))?;
        let total = v
            .pointer("/response/metadata/total_matching_records")
            .and_then(|x| x.as_u64())
            .unwrap_or(0);
        let cards: Vec<StoreCard> = v
            .pointer("/response/store_items")
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().filter_map(parse_store_browse_item).collect())
            .unwrap_or_default();
        let has_more = (q.start as u64 + cards.len() as u64) < total && !cards.is_empty();
        return Ok(StoreCatalogPage {
            cards,
            total_count: total,
            start: q.start,
            has_more,
            label: "Lançamentos em Breve".to_string(),
        });
    }

    // 5. Full Catalog Search & Filter Pipeline (144,000+ games: Explore, Specials, Free, Linux, Tags, Price, Sort)
    let mut params: Vec<(&str, String)> = vec![
        ("infinite", "1".to_string()),
        ("category1", "998".to_string()),
        ("cc", "BR".to_string()),
        ("l", "brazilian".to_string()),
        ("start", q.start.to_string()),
        ("count", count.to_string()),
    ];
    let trimmed = q.term.trim();
    if !trimmed.is_empty() {
        params.push(("term", trimmed.to_string()));
    }
    if q.section == StoreSection::Specials || q.specials_only {
        params.push(("specials", "1".to_string()));
    }
    if q.linux_only {
        params.push(("os", "linux".to_string()));
    }
    if q.section == StoreSection::FreeToPlay || q.free_only {
        params.push(("maxprice", "free".to_string()));
    } else if let Some(max_brl) = q.max_price_brl {
        params.push(("maxprice", max_brl.to_string()));
    }
    if let Some(tid) = q.tag_id {
        params.push(("tags", tid.to_string()));
    }
    let sort_p = q.sort.steam_param();
    if !sort_p.is_empty() {
        params.push(("sort_by", sort_p.to_string()));
    }

    let v: serde_json::Value = http
        .get("https://store.steampowered.com/search/results/")
        .query(&params)
        .send()
        .await
        .map_err(|e| format!("Store search: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Store search HTTP: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Store search JSON: {e}"))?;

    let total = v.get("total_count").and_then(|x| x.as_u64()).unwrap_or(0);
    let html = v.get("results_html").and_then(|x| x.as_str()).unwrap_or("");
    let appids = extract_search_appids(html);

    let cards = if !appids.is_empty() {
        fetch_store_items_batch(http, &appids).await?
    } else if !trimmed.is_empty() && q.start == 0 {
        // Fallback to IStoreQueryService/SearchSuggestions for fuzzy title matches
        let payload = serde_json::json!({
            "search_term": trimmed,
            "max_results": count,
            "context": { "language": "brazilian", "country_code": "BR", "steam_realm": 1 },
            "data_request": {
                "include_basic_info": true,
                "include_assets": true,
                "include_reviews": true,
                "include_platforms": true
            }
        });
        let sv: serde_json::Value = http
            .get("https://api.steampowered.com/IStoreQueryService/SearchSuggestions/v1/")
            .query(&[("input_json", payload.to_string())])
            .send()
            .await
            .map_err(|e| format!("Suggestions: {e}"))?
            .json()
            .await
            .map_err(|e| format!("Suggestions JSON: {e}"))?;
        sv.pointer("/response/store_items")
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().filter_map(parse_store_browse_item).collect())
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let has_more = (q.start as u64 + cards.len() as u64) < total && !cards.is_empty();
    let label = if !trimmed.is_empty() {
        format!("Busca: \"{trimmed}\"")
    } else if q.section == StoreSection::Specials || q.specials_only {
        "Promoções na Loja Steam".to_string()
    } else if q.section == StoreSection::FreeToPlay || q.free_only {
        "Gratuitos para Jogar".to_string()
    } else {
        "Catálogo Completo Steam".to_string()
    };

    let total_count = total.max(cards.len() as u64);
    Ok(StoreCatalogPage {
        cards,
        total_count,
        start: q.start,
        has_more,
        label,
    })
}

/// Fetches all 430 localized PT-BR Steam tags from `IStoreService/GetMostPopularTags/v1`.
pub async fn fetch_popular_tags(http: &reqwest::Client) -> Result<Vec<StoreTag>, String> {
    let v: serde_json::Value = http
        .get("https://api.steampowered.com/IStoreService/GetMostPopularTags/v1/")
        .query(&[("language", "brazilian")])
        .send()
        .await
        .map_err(|e| format!("Tags: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Tags HTTP: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Tags JSON: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = v.pointer("/response/tags").and_then(|x| x.as_array()) {
        for t in arr {
            let id = t.get("tagid").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let name = t.get("name").and_then(|x| x.as_str()).unwrap_or("").trim();
            if id > 0 && !name.is_empty() {
                out.push(StoreTag {
                    tag_id: id,
                    name: name.to_string(),
                });
            }
        }
    }
    Ok(out)
}

/// Fetches full rich Store Game Page details in parallel:
/// `appdetails` (screenshots, trailers, full description, requirements, DLCs, editions, achievements)
/// + `IStoreBrowseService` (review label & %) + `GetNumberOfCurrentPlayers` (live players).
pub async fn fetch_app_details(http: &reqwest::Client, app_id: u32) -> Result<StoreAppDetails, String> {
    let det_url = format!(
        "https://store.steampowered.com/api/appdetails?appids={app_id}&cc=BR&l=brazilian"
    );
    let single_id = [app_id];
    let (det_res, browse_res, players_opt) = tokio::join!(
        async {
            let resp = http
                .get(&det_url)
                .send()
                .await
                .map_err(|e| format!("appdetails: {e}"))?;
            resp.json::<serde_json::Value>()
                .await
                .map_err(|e| format!("appdetails JSON: {e}"))
        },
        fetch_store_items_batch(http, &single_id),
        fetch_current_players(http, app_id),
    );

    let v = det_res?;
    let entry = v
        .get(&app_id.to_string())
        .ok_or_else(|| "Resposta vazia em appdetails".to_string())?;
    if entry.get("success").and_then(|x| x.as_bool()) != Some(true) {
        return Err("Detalhes indisponíveis para este AppID".to_string());
    }
    let d = entry
        .get("data")
        .ok_or_else(|| "Sem bloco data em appdetails".to_string())?;
    let is_free = d.get("is_free").and_then(|x| x.as_bool()).unwrap_or(false);
    let po = d.get("price_overview");
    let discount_percent = po
        .and_then(|p| p.get("discount_percent"))
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as u32;
    let price_text = if is_free {
        "Gratuito para Jogar".to_string()
    } else {
        po.and_then(|p| p.get("final_formatted"))
            .and_then(|x| x.as_str())
            .unwrap_or("Indisponível / Em breve")
            .to_string()
    };
    let original_price_text = if discount_percent > 0 {
        po.and_then(|p| p.get("initial_formatted"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };

    let short_description = strip_html_to_text(
        d.get("short_description").and_then(|x| x.as_str()).unwrap_or(""),
    );
    let about_raw = d
        .get("about_the_game")
        .or_else(|| d.get("detailed_description"))
        .and_then(|x| x.as_str())
        .unwrap_or("");
    let about_text = strip_html_to_text(about_raw);

    let screenshots: Vec<StoreScreenshot> = d
        .get("screenshots")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .take(20)
                .filter_map(|s| {
                    let id = s.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
                    let thumb = s.get("path_thumbnail").and_then(|x| x.as_str())?.to_string();
                    let full = s
                        .get("path_full")
                        .and_then(|x| x.as_str())
                        .unwrap_or(&thumb)
                        .to_string();
                    Some(StoreScreenshot {
                        id,
                        thumb_url: thumb,
                        full_url: full,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let trailers: Vec<StoreTrailer> = d
        .get("movies")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .take(8)
                .filter_map(|m| {
                    let id = m.get("id").and_then(|x| x.as_u64()).unwrap_or(0);
                    let name = m
                        .get("name")
                        .and_then(|x| x.as_str())
                        .unwrap_or("Trailer")
                        .to_string();
                    let thumbnail_url = m
                        .get("thumbnail")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    let stream_url = m
                        .get("hls_h264")
                        .and_then(|x| x.as_str())
                        .or_else(|| m.pointer("/mp4/max").and_then(|x| x.as_str()))
                        .or_else(|| m.pointer("/mp4/480").and_then(|x| x.as_str()))
                        .or_else(|| m.pointer("/webm/max").and_then(|x| x.as_str()))
                        .or_else(|| m.pointer("/webm/480").and_then(|x| x.as_str()))
                        .unwrap_or("")
                        .to_string();
                    if stream_url.is_empty() {
                        return None;
                    }
                    Some(StoreTrailer {
                        id,
                        name,
                        thumbnail_url,
                        stream_url,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let mut editions = Vec::new();
    if let Some(groups) = d.get("package_groups").and_then(|x| x.as_array()) {
        for g in groups {
            if let Some(subs) = g.get("subs").and_then(|x| x.as_array()) {
                for s in subs.iter().take(6) {
                    let pkg = s.get("packageid").and_then(|x| x.as_u64()).unwrap_or(0);
                    let opt_raw = s.get("option_text").and_then(|x| x.as_str()).unwrap_or("");
                    let label = strip_html_to_text(opt_raw);
                    let disc = s
                        .get("percent_savings_text")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let is_free_lic = s
                        .get("is_free_license")
                        .and_then(|x| x.as_bool())
                        .unwrap_or(false);
                    let cents = s
                        .get("price_in_cents_with_discount")
                        .and_then(|x| x.as_u64())
                        .unwrap_or(0);
                    let ptext = if is_free_lic || cents == 0 {
                        "Gratuito".to_string()
                    } else {
                        format_brl_cents(cents)
                    };
                    if !label.is_empty() {
                        editions.push(StoreEdition {
                            package_id: pkg,
                            label,
                            discount_text: disc,
                            price_text: ptext,
                            is_free: is_free_lic || cents == 0,
                        });
                    }
                }
            }
        }
    }

    let dlc_ids: Vec<u32> = d
        .get("dlc")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).take(12).collect())
        .unwrap_or_default();

    let pc_min_req = strip_html_to_text(
        d.pointer("/pc_requirements/minimum")
            .and_then(|x| x.as_str())
            .unwrap_or(""),
    );
    let pc_rec_req = strip_html_to_text(
        d.pointer("/pc_requirements/recommended")
            .and_then(|x| x.as_str())
            .unwrap_or(""),
    );
    let linux_min_req = strip_html_to_text(
        d.pointer("/linux_requirements/minimum")
            .and_then(|x| x.as_str())
            .unwrap_or(""),
    );

    let achievements_total = d
        .pointer("/achievements/total")
        .and_then(|x| x.as_u64())
        .unwrap_or(0) as u32;
    let highlighted_achievements: Vec<HighlightAchievement> = d
        .pointer("/achievements/highlighted")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .take(10)
                .filter_map(|a| {
                    let name = a
                        .get("localized_name")
                        .or_else(|| a.get("name"))
                        .and_then(|x| x.as_str())?
                        .to_string();
                    let icon_url = a.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    Some(HighlightAchievement { name, icon_url })
                })
                .collect()
        })
        .unwrap_or_default();

    let (review_label, review_percent, review_count) = match browse_res {
        Ok(cards) if !cards.is_empty() => (
            cards[0].review_label.clone(),
            cards[0].review_percent,
            cards[0].review_count,
        ),
        _ => (String::new(), None, 0),
    };

    Ok(StoreAppDetails {
        app_id,
        name: d
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or("Steam App")
            .to_string(),
        short_description,
        about_text,
        developers: d
            .get("developers")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        publishers: d
            .get("publishers")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        genres: d
            .get("genres")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|g| g.get("description").and_then(|s| s.as_str()).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        categories: d
            .get("categories")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .take(10)
                    .filter_map(|g| g.get("description").and_then(|s| s.as_str()).map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        price_text,
        original_price_text,
        discount_percent,
        is_free,
        header_url: d
            .get("header_image")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        linux: d
            .pointer("/platforms/linux")
            .and_then(|x| x.as_bool())
            .unwrap_or(false),
        windows: d
            .pointer("/platforms/windows")
            .and_then(|x| x.as_bool())
            .unwrap_or(true),
        release_date: d
            .pointer("/release_date/date")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        metacritic: d
            .pointer("/metacritic/score")
            .and_then(|x| x.as_u64())
            .map(|x| x as u32),
        recommendations_total: d
            .pointer("/recommendations/total")
            .and_then(|x| x.as_u64()),
        review_label,
        review_percent,
        review_count,
        current_players: players_opt,
        screenshots,
        trailers,
        editions,
        dlc_ids,
        pc_min_req,
        pc_rec_req,
        linux_min_req,
        achievements_total,
        highlighted_achievements,
    })
}

pub async fn fetch_current_players(http: &reqwest::Client, app_id: u32) -> Option<u32> {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetNumberOfCurrentPlayers/v1/?appid={app_id}"
    );
    let resp = http.get(&url).timeout(Duration::from_secs(5)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: serde_json::Value = resp.json().await.ok()?;
    if v.pointer("/response/result").and_then(|x| x.as_u64()) != Some(1) {
        return None;
    }
    v.pointer("/response/player_count")
        .and_then(|x| x.as_u64())
        .map(|n| n as u32)
}

pub async fn fetch_app_news(
    http: &reqwest::Client,
    app_id: u32,
    count: usize,
) -> Result<Vec<AppNewsItem>, String> {
    // Prefer official developer announcements first, fallback to general feed if empty.
    for feeds in ["steam_community_announcements", ""] {
        let mut req = http
            .get("https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/")
            .query(&[
                ("appid", app_id.to_string()),
                ("count", count.to_string()),
                ("maxlength", "1400".to_string()),
            ]);
        if !feeds.is_empty() {
            req = req.query(&[("feeds", feeds)]);
        }
        let Ok(resp) = req.send().await else { continue };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(v) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        let items = v
            .pointer("/appnews/newsitems")
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();
        if items.is_empty() {
            continue;
        }
        let mut out = Vec::new();
        for it in items {
            let title = it.get("title").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            if title.is_empty() {
                continue;
            }
            let full = strip_html_to_text(it.get("contents").and_then(|x| x.as_str()).unwrap_or(""));
            let excerpt = if full.chars().count() > 220 {
                let s: String = full.chars().take(220).collect();
                format!("{s}…")
            } else {
                full.clone()
            };
            out.push(AppNewsItem {
                title,
                author: it.get("author").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                feed_label: it
                    .get("feedlabel")
                    .and_then(|x| x.as_str())
                    .unwrap_or("Notícias Steam")
                    .to_string(),
                date_unix: it.get("date").and_then(|x| x.as_u64()).unwrap_or(0),
                excerpt,
                full_text: full,
                url: it.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            });
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }
    Ok(Vec::new())
}

pub async fn fetch_global_achievements(
    http: &reqwest::Client,
    app_id: u32,
) -> Result<Vec<GlobalAchievement>, String> {
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={app_id}"
    );
    let resp = http
        .get(&url)
        .timeout(Duration::from_secs(7))
        .send()
        .await
        .map_err(|e| format!("Achievements: {e}"))?;
    if !resp.status().is_success() {
        return Ok(Vec::new());
    }
    let v: serde_json::Value = resp.json().await.map_err(|e| format!("Achievements JSON: {e}"))?;
    let mut out: Vec<GlobalAchievement> = v
        .pointer("/achievementpercentages/achievements")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    let api = a.get("name").and_then(|x| x.as_str())?.to_string();
                    let pct = a
                        .get("percent")
                        .and_then(|x| x.as_f64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))
                        .unwrap_or(0.0);
                    let display = prettify_achievement_api_name(&api);
                    Some(GlobalAchievement {
                        api_name: api,
                        display_name: display,
                        percent: pct.clamp(0.0, 100.0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| {
        b.percent
            .partial_cmp(&a.percent)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(out)
}

fn prettify_achievement_api_name(raw: &str) -> String {
    let clean = raw
        .trim_start_matches("ACH_")
        .trim_start_matches("ACHIEVEMENT_")
        .replace('_', " ");
    let mut out = String::with_capacity(clean.len() + 4);
    let mut prev_lower = false;
    for ch in clean.chars() {
        if prev_lower && ch.is_uppercase() {
            out.push(' ');
        }
        out.push(ch);
        prev_lower = ch.is_lowercase();
    }
    out.trim().to_string()
}

pub async fn fetch_protondb_tier(http: &reqwest::Client, app_id: u32) -> Option<ProtonDbSummary> {
    #[derive(Deserialize)]
    struct Pdb {
        #[serde(default)]
        tier: String,
        #[serde(default)]
        total: u32,
    }
    let url = format!("https://www.protondb.com/api/v1/reports/summaries/{app_id}.json");
    let resp = http
        .get(&url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let p: Pdb = resp.json().await.ok()?;
    if p.tier.is_empty() {
        return None;
    }
    Some(ProtonDbSummary {
        tier: p.tier,
        total_reports: p.total,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtKind {
    Cover,
    Header,
    Hero,
}

/// Fetches and caches Steam CDN artwork locally (`~/.cache/soberano/steam/art/`).
pub async fn fetch_or_cached_art(
    http: &reqwest::Client,
    app_id: u32,
    kind: ArtKind,
) -> Option<PathBuf> {
    let dir = ensure_cache_dir("art");
    let fname = match kind {
        ArtKind::Cover => format!("{app_id}_cover.jpg"),
        ArtKind::Header => format!("{app_id}_header.jpg"),
        ArtKind::Hero => format!("{app_id}_hero.jpg"),
    };
    let path = dir.join(fname);
    if path.is_file() && fs::metadata(&path).map(|m| m.len() > 256).unwrap_or(false) {
        return Some(path);
    }

    let urls: Vec<String> = match kind {
        ArtKind::Cover => vec![
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"),
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"),
        ],
        ArtKind::Header => vec![
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"),
        ],
        ArtKind::Hero => vec![
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_hero.jpg"),
            format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"),
        ],
    };

    for url in urls {
        if let Ok(resp) = http.get(&url).timeout(Duration::from_secs(7)).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if bytes.len() > 256 {
                        let tmp = path.with_extension("jpg.tmp");
                        if fs::write(&tmp, &bytes).is_ok() {
                            let _ = fs::rename(&tmp, &path);
                            return Some(path);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Fetches and caches arbitrary Steam CDN media URLs (screenshots, trailer thumbnails, icons).
pub async fn fetch_or_cached_url(
    http: &reqwest::Client,
    subdir: &str,
    key: &str,
    url: &str,
) -> Option<PathBuf> {
    if url.trim().is_empty() {
        return None;
    }
    let dir = ensure_cache_dir(subdir);
    let safe_key: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let path = dir.join(format!("{safe_key}.jpg"));
    if path.is_file() && fs::metadata(&path).map(|m| m.len() > 256).unwrap_or(false) {
        return Some(path);
    }
    let resp = http.get(url).timeout(Duration::from_secs(10)).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().await.ok()?;
    if bytes.len() <= 256 {
        return None;
    }
    let tmp = path.with_extension("jpg.tmp");
    if fs::write(&tmp, &bytes).is_ok() {
        let _ = fs::rename(&tmp, &path);
        return Some(path);
    }
    None
}

/// Curated fast-access Steam genres/tags (PT-BR) for instant filter chips before the 430-tag list loads.
pub fn quick_store_tags() -> &'static [(u32, &'static str)] {
    &[
        (19, "Ação"),
        (122, "RPG"),
        (21, "Aventura"),
        (492, "Indie"),
        (9, "Estratégia"),
        (599, "Simulação"),
        (1695, "Mundo Aberto"),
        (1685, "Cooperativo"),
        (1662, "Sobrevivência"),
        (1667, "Terror"),
        (1716, "Roguelike"),
        (1663, "FPS"),
        (699, "Corrida"),
        (701, "Esportes"),
        (4085, "Anime"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_html_and_bbcode_cleans_descriptions_and_requirements() {
        let html = "<strong>Mínimos:</strong><br><ul class=\"bb_ul\"><li><strong>SO:</strong> Windows 10 &amp; Linux</li><li><strong>RAM:</strong> 16 GB</li></ul>[img]{STEAM_CLAN_IMAGE}/abc.png[/img]<p>Pronto!</p>";
        let txt = strip_html_to_text(html);
        assert!(txt.contains("Mínimos:"));
        assert!(txt.contains("• SO: Windows 10 & Linux"));
        assert!(txt.contains("• RAM: 16 GB"));
        assert!(txt.contains("Pronto!"));
        assert!(!txt.contains('<'));
        assert!(!txt.contains("STEAM_CLAN_IMAGE"));
    }

    #[test]
    fn extract_search_appids_parses_unique_ids() {
        let sample = r#"<a data-ds-appid="227300"></a><a data-ds-appid="1030300,999"></a><a data-ds-appid="227300"></a>"#;
        assert_eq!(extract_search_appids(sample), vec![227300, 1030300]);
    }
}
