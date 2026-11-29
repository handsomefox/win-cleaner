//! Toolkit-agnostic category mapping, filtering, sorting, and text summaries.
//! Everything here is unit-tested without a GUI.

use cleaner_core::{EMPTY_FOLDERS_APP, ExecResult, Group, Plan};
use jiff::{Timestamp, ZonedDateTime};

use crate::strings::UiText;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SortMode {
    #[default]
    Name,
    SizeDesc,
    SizeAsc,
}

/// The fixed set of app categories, in sidebar display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Category {
    Browsers,
    Chat,
    Development,
    Gaming,
    Media,
    System,
    Creative,
    EmptyFolders,
    Other,
}

impl Category {
    /// Every category, in sidebar order.
    pub(crate) const ALL: [Category; 9] = [
        Category::Browsers,
        Category::Chat,
        Category::Development,
        Category::Gaming,
        Category::Media,
        Category::System,
        Category::Creative,
        Category::EmptyFolders,
        Category::Other,
    ];

    /// The localized display name for this category.
    pub(crate) fn label(self, texts: &UiText) -> &str {
        match self {
            Category::Browsers => texts.category_browsers,
            Category::Chat => texts.category_chat,
            Category::Development => texts.category_development,
            Category::Gaming => texts.category_gaming,
            Category::Media => texts.category_media,
            Category::System => texts.category_system,
            Category::Creative => texts.category_creative,
            Category::EmptyFolders => texts.category_empty_folders,
            Category::Other => texts.category_other,
        }
    }
}

/// One collapsible category section on the selection screen.
pub(crate) struct CategoryView {
    pub category: Category,
    pub name: String,
    pub apps: Vec<AppView>,
    pub bytes: u64,
}

/// One collapsible app section inside a category. `indices` point into
/// `plan.groups` so the UI mutates selection state without holding
/// references.
pub(crate) struct AppView {
    pub app: String,
    pub indices: Vec<usize>,
    pub bytes: u64,
}

impl AppView {
    /// How many rows its card takes: one for a single target, which carries
    /// the app name, otherwise a header row plus one row per target.
    pub(crate) fn card_rows(&self) -> usize {
        match self.indices.len() {
            1 => 1,
            n => n + 1,
        }
    }
}

/// Assigns cards of the given row `heights` to `columns` columns, each card
/// to the shortest column so far (leftmost on a tie). Returns card indices
/// per column. Cards of equal height fill row by row.
pub(crate) fn pack_columns(heights: &[usize], columns: usize) -> Vec<Vec<usize>> {
    let mut packed = vec![Vec::new(); columns.max(1)];
    let mut filled = vec![0; packed.len()];
    for (card, &height) in heights.iter().enumerate() {
        let (shortest, _) = filled
            .iter()
            .enumerate()
            .min_by_key(|&(column, &rows)| (rows, column))
            .expect("at least one column");
        packed[shortest].push(card);
        filled[shortest] += height;
    }
    packed
}

/// Maps an app name to its [`Category`].
pub(crate) fn category_of(app_name: &str) -> Category {
    match app_name.to_lowercase().as_str() {
        "chrome" | "chrome beta" | "chrome dev" | "chrome canary" | "chrome for testing"
        | "chromium" | "edge" | "firefox" | "brave" | "opera" | "opera gx" | "vivaldi" => {
            Category::Browsers
        }
        "discord" | "slack" | "signal" | "teams (classic)" | "teams (new)" | "telegram"
        | "thunderbird" | "whatsapp" | "zoom" => Category::Chat,
        "cargo" | "go modules" | "npm" | "yarn" | "pnpm" | "pip" | "gradle" | "maven" | "nuget"
        | "jetbrains" | "vscode" | "vscodium" | "cursor" | "github desktop" | "postman"
        | "android studio" | "uv" | "bun" | "cypress" | "playwright" | "visual studio"
        | "unity" => Category::Development,
        "battle.net"
        | "battlefield 2042"
        | "ea/origin"
        | "epic games launcher"
        | "gog galaxy"
        | "steam"
        | "vortex"
        | "ubisoft connect"
        | "rockstar games launcher"
        | "osu! (lazer)"
        | "riot client"
        | "minecraft"
        | "roblox"
        | "dlss updater" => Category::Gaming,
        "spotify" | "obs studio" | "vlc" => Category::Media,
        "amd"
        | "crash dumps"
        | "nvidia"
        | "powertoys"
        | "razer synapse"
        | "windows"
        | "windows error reporting"
        | "cloudflare warp" => Category::System,
        "adobe" | "blender" | "figma" => Category::Creative,
        "empty folders" => Category::EmptyFolders,
        _ => Category::Other,
    }
}

/// A cache group is an "empty target" when the scan found nothing worth
/// freeing: zero bytes, whether the target was missing entirely or its
/// matched paths are already empty (e.g. right after a cleanup). The one
/// exception is empty-folder groups with matched paths — there the folders
/// themselves are the deletable payload, so they stay visible.
pub(crate) fn is_empty_target(group: &Group) -> bool {
    group.bytes == 0 && (group.targets.is_empty() || group.app != EMPTY_FOLDERS_APP)
}

/// Whether a select-all box may check this target, and counts it. An empty
/// target that could not be read is shown but left out: cleaning it would
/// only fail again. Ticking its own box still selects it.
pub(crate) fn takes_select_all(group: &Group) -> bool {
    !is_empty_target(group) || group.errs.is_empty()
}

/// Whether `group` is checked after a select-all box is set to `select`.
/// Checking all leaves a target the box does not cover as it was, so one
/// checked by hand stays checked. Clearing all clears every target.
pub(crate) fn select_all_result(group: &Group, select: bool) -> bool {
    if select {
        group.on || takes_select_all(group)
    } else {
        false
    }
}

/// How many empty folders the checked empty-folder rows would remove.
pub(crate) fn checked_empty_folders(plan: &Plan) -> usize {
    plan.groups
        .iter()
        .filter(|group| group.on && group.app == EMPTY_FOLDERS_APP)
        .map(|group| group.targets.len())
        .sum()
}

/// Whether "Show empty" hides this target: an empty target the scan had no
/// trouble reading. One that could not be read, such as Prefetch without
/// administrator rights, stays in view with its error.
pub(crate) fn is_hidden_when_empty(group: &Group) -> bool {
    is_empty_target(group) && group.errs.is_empty()
}

/// Restricts and orders the cache targets shown on the selection screen.
pub(crate) struct ViewFilter<'a> {
    /// When set, only this category's apps are returned.
    pub category: Option<Category>,
    pub search: &'a str,
    pub sort: SortMode,
    /// When false, empty targets ([`is_hidden_when_empty`]) are hidden.
    pub show_empty: bool,
}

/// Applies the search and empty-target filters and the sort mode to the
/// apps. Targets within an app keep the catalog's order, such as Stable,
/// Beta, Dev, Canary, whatever their sizes.
fn filtered_app_groups(plan: &Plan, filter: &ViewFilter) -> Vec<AppView> {
    let search = filter.search.trim().to_lowercase();
    let mut apps: Vec<AppView> = plan
        .by_app()
        .into_iter()
        .filter_map(|group| {
            let visible: Vec<usize> = group
                .indices
                .into_iter()
                .filter(|&index| {
                    let g = &plan.groups[index];
                    if !filter.show_empty && is_hidden_when_empty(g) {
                        return false;
                    }
                    if search.is_empty() {
                        return true;
                    }
                    format!("{} {}", g.app, g.label)
                        .to_lowercase()
                        .contains(&search)
                })
                .collect();
            if visible.is_empty() {
                return None;
            }
            let bytes = visible.iter().map(|&index| plan.groups[index].bytes).sum();
            Some(AppView {
                app: group.app,
                indices: visible,
                bytes,
            })
        })
        .collect();

    match filter.sort {
        SortMode::SizeDesc => apps.sort_by_key(|app| std::cmp::Reverse(app.bytes)),
        SortMode::SizeAsc => apps.sort_by_key(|app| app.bytes),
        SortMode::Name => {}
    }
    apps
}

/// Groups the filtered apps into category sections, honoring the category
/// restriction and sort mode (alphabetical for [`SortMode::Name`]).
pub(crate) fn visible_categories(
    texts: &UiText,
    plan: &Plan,
    filter: &ViewFilter,
) -> Vec<CategoryView> {
    let mut order: Vec<Category> = Vec::new();
    let mut categories: Vec<CategoryView> = Vec::new();
    for app in filtered_app_groups(plan, filter) {
        let category = category_of(&app.app);
        if filter.category.is_some_and(|only| only != category) {
            continue;
        }
        let position = if let Some(position) = order.iter().position(|&c| c == category) {
            position
        } else {
            order.push(category);
            categories.push(CategoryView {
                category,
                name: category.label(texts).to_owned(),
                apps: Vec::new(),
                bytes: 0,
            });
            categories.len() - 1
        };
        categories[position].bytes += app.bytes;
        categories[position].apps.push(app);
    }

    match filter.sort {
        SortMode::SizeDesc => categories.sort_by_key(|category| std::cmp::Reverse(category.bytes)),
        SortMode::SizeAsc => categories.sort_by_key(|category| category.bytes),
        SortMode::Name => categories.sort_by(|a, b| a.name.cmp(&b.name)),
    }
    categories
}

/// One sidebar row: a category, how many of its apps the plan holds, and their
/// combined size. Computed unfiltered so the sidebar stays stable.
pub(crate) struct CategorySummary {
    pub category: Category,
    pub apps: usize,
    pub bytes: u64,
}

/// Per-category app counts and sizes across the whole plan, in sidebar order.
/// Categories with no apps are omitted.
pub(crate) fn category_summaries(plan: &Plan) -> Vec<CategorySummary> {
    // Drawn every frame, so each app is mapped to its category once rather
    // than once per category.
    let apps: Vec<(Category, u64)> = plan
        .by_app()
        .iter()
        .map(|group| (category_of(&group.app), group.bytes))
        .collect();
    Category::ALL
        .into_iter()
        .filter_map(|category| {
            let mut summary = CategorySummary {
                category,
                apps: 0,
                bytes: 0,
            };
            for &(app_category, bytes) in &apps {
                if app_category != category {
                    continue;
                }
                summary.apps += 1;
                summary.bytes += bytes;
            }
            (summary.apps > 0).then_some(summary)
        })
        .collect()
}

/// How a cleanup target is identified between runs: its app and label. Paths
/// change with the machine, but these two are the catalog's own names.
pub(crate) type TargetKey = (String, String);

/// The keys of every target checked right now, empty-folder rows included.
/// This is what a preset stores, and what an elevated copy is handed: the
/// selection as it stands, with nothing carried over from a previous run.
/// Empty-folder labels name the root they sweep, such as `AppData\Local`, so
/// a key saved on one machine matches on another.
pub(crate) fn selected_keys(plan: &Plan) -> Vec<TargetKey> {
    plan.groups
        .iter()
        .filter(|group| group.on)
        .map(|group| (group.app.clone(), group.label.clone()))
        .collect()
}

/// Whether this run could offer the target at all. An empty target is hidden
/// by default and worth nothing, and a target whose program is running would
/// be skipped, so neither checkbox is an answer the user gave. Anything else
/// is: they saw it and left it on or off.
fn answerable(group: &Group) -> bool {
    !is_empty_target(group) && group.running.is_none()
}

/// Every target checked now, plus the keys in `previous` this run could not
/// ask about. This is what Update stores in a preset, empty-folder rows
/// included.
///
/// Carrying those keys forward is what keeps a selection alive across a run
/// where the target was empty, its program was running, or its app was gone.
/// Reading the plan alone would drop the key for good. A target this run did
/// offer, left unchecked, is dropped: the user saw it and cleared it.
pub(crate) fn updated_keys(plan: &Plan, previous: &[TargetKey]) -> Vec<TargetKey> {
    let mut keys = selected_keys(plan);
    let answered: std::collections::HashSet<(&str, &str)> = plan
        .groups
        .iter()
        .filter(|group| answerable(group))
        .map(|group| (group.app.as_str(), group.label.as_str()))
        .collect();
    for (app, label) in previous {
        if answered.contains(&(app.as_str(), label.as_str())) {
            continue;
        }
        if !keys.iter().any(|(a, l)| a == app && l == label) {
            keys.push((app.clone(), label.clone()));
        }
    }
    keys
}

/// What to remember after this run: [`updated_keys`] without empty-folder
/// rows. Removing empty folders is a choice made for one run, and the restore
/// at launch leaves them unchecked anyway.
///
/// One consequence: with empty targets listed, an empty one shows unchecked
/// yet stays remembered, so clearing its box does not forget it. Resetting the
/// selection does.
pub(crate) fn remembered_keys(plan: &Plan, previous: &[TargetKey]) -> Vec<TargetKey> {
    let mut keys = updated_keys(plan, previous);
    keys.retain(|(app, _)| app != EMPTY_FOLDERS_APP);
    keys
}

/// Whether applying a saved selection checks the empty-folder rows it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EmptyFolderRows {
    /// The user asked for this selection just now: by picking a preset, or
    /// through the copy that restarted with administrator rights.
    Check,
    /// The selection comes back at launch, from the startup preset or the
    /// last run. Removing empty folders stays a choice made each run.
    Leave,
}

/// Whether applying a saved selection that names `group` checks it.
///
/// An empty target stays unchecked, because this run has nothing to offer
/// for it and checking it would only queue a folder that frees no space. A
/// target whose program is running stays unchecked, because cleanup would
/// skip it. The keys of both are still remembered, so each comes back the run
/// it can be cleaned again. An empty-folder row is checked only with
/// [`EmptyFolderRows::Check`].
fn checks_on_apply(group: &Group, rows: EmptyFolderRows) -> bool {
    answerable(group) && (group.app != EMPTY_FOLDERS_APP || rows == EmptyFolderRows::Check)
}

/// Checks exactly the targets named by `keys` that [`checks_on_apply`]
/// allows, and clears the rest.
pub(crate) fn apply_saved_selection(plan: &mut Plan, keys: &[TargetKey], rows: EmptyFolderRows) {
    let saved: std::collections::HashSet<(&str, &str)> = keys
        .iter()
        .map(|(app, label)| (app.as_str(), label.as_str()))
        .collect();
    for group in &mut plan.groups {
        group.on = checks_on_apply(group, rows)
            && saved.contains(&(group.app.as_str(), group.label.as_str()));
    }
    plan.recompute_totals();
}

/// What picking a preset does with one of its targets on this scan. The
/// order is the order the preset's contents are listed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PresetTargetStatus {
    /// Picking the preset checks it.
    Checks,
    /// Its program is running, so cleanup would skip it.
    Running,
    /// It holds nothing to clean right now. The scan cannot tell a target
    /// that is missing from one an exclusion covers, so this says neither.
    NothingNow,
    /// An empty-folder row whose root holds no empty folders right now.
    NoEmptyFolders,
    /// The catalog no longer has a target under this name.
    Gone,
}

/// Each target `keys` names, with what picking the preset does with it on
/// this scan: the targets it checks first, then the rest, each part in the
/// preset's own order.
pub(crate) fn preset_targets<'a>(
    plan: &Plan,
    keys: &'a [TargetKey],
) -> Vec<(&'a TargetKey, PresetTargetStatus)> {
    let mut out: Vec<_> = keys
        .iter()
        .map(|key| {
            let group = plan
                .groups
                .iter()
                .find(|group| group.app == key.0 && group.label == key.1);
            let status = match group {
                Some(group) if checks_on_apply(group, EmptyFolderRows::Check) => {
                    PresetTargetStatus::Checks
                }
                Some(group) if group.running.is_some() => PresetTargetStatus::Running,
                Some(_) => PresetTargetStatus::NothingNow,
                // An empty-folder row exists only while its root holds one.
                None if key.0 == EMPTY_FOLDERS_APP => PresetTargetStatus::NoEmptyFolders,
                None => PresetTargetStatus::Gone,
            };
            (key, status)
        })
        .collect();
    out.sort_by_key(|(_, status)| *status);
    out
}

/// The folders an empty-folder row would remove, as listed to the user: the
/// top of each empty subtree, not every folder inside one.
///
/// Every folder in a subtree is empty, and cleanup removes the ones inside
/// before the top, so the top stands for all of them.
pub(crate) fn empty_folder_tops(group: &Group) -> Vec<&std::path::Path> {
    let paths: std::collections::HashSet<&std::path::Path> = group
        .targets
        .iter()
        .map(|target| target.path.as_path())
        .collect();
    group
        .targets
        .iter()
        .map(|target| target.path.as_path())
        .filter(|path| path.parent().is_none_or(|parent| !paths.contains(parent)))
        .collect()
}

/// How many targets "Show empty" hides ([`is_hidden_when_empty`]).
pub(crate) fn empty_target_count(plan: &Plan) -> usize {
    plan.groups
        .iter()
        .filter(|g| is_hidden_when_empty(g))
        .count()
}

/// Whole-plan totals for the status bar: distinct apps, target count, and the
/// summed estimated size.
pub(crate) fn plan_overview(plan: &Plan) -> (usize, usize, u64) {
    let apps = plan.by_app().len();
    let items = plan.groups.len();
    let bytes = plan.groups.iter().map(|g| g.bytes).sum();
    (apps, items, bytes)
}

/// How many app cards fit side by side in `width`, each at least `min_card`
/// wide with `gap` between neighbours, capped at `max`. Never less than one.
pub(crate) fn grid_columns(width: f32, min_card: f32, gap: f32, max: usize) -> usize {
    let fit = ((width + gap) / (min_card + gap)).floor();
    if fit.is_nan() || fit < 1.0 {
        return 1;
    }
    #[expect(clippy::cast_possible_truncation, reason = "a whole, positive count")]
    #[expect(clippy::cast_sign_loss, reason = "a whole, positive count")]
    let fit = fit as usize;
    fit.clamp(1, max.max(1))
}

/// Header summary for the selection screen: selection chip text plus the
/// savings chip text (empty when nothing is selected).
pub(crate) fn cache_selection_summary(texts: &UiText, plan: &mut Plan) -> (String, String) {
    plan.recompute_totals();
    let selection = texts.items_selected(plan.selected);
    let savings = if plan.total_bytes > 0 {
        texts.estimated_savings(plan.total_bytes)
    } else {
        String::new()
    };
    (selection, savings)
}

/// Headline for a finished cleanup, shown in the header and on the results
/// screen.
pub(crate) fn cleanup_result_headline<'a>(texts: &'a UiText, result: &ExecResult) -> &'a str {
    if result.stopped {
        texts.result_cleanup_stopped
    } else if result.error_count > 0 {
        texts.result_cleanup_with_errors
    } else {
        texts.result_cleanup_complete
    }
}

/// Headline plus summary line for the results screen.
pub(crate) fn cleanup_result_summary(texts: &UiText, result: &ExecResult) -> (String, String) {
    (
        cleanup_result_headline(texts, result).to_owned(),
        texts.cache_result_summary(result),
    )
}

/// Joins non-empty parts with the `  |  ` separator used across summaries.
pub(crate) fn summary_line(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("  |  ")
}

pub(crate) fn format_duration(ms: i64) -> String {
    if ms <= 0 {
        return "--".to_owned();
    }
    // Round to the nearest second (ms is positive here).
    let seconds = (ms + 500) / 1000;
    let (hours, minutes, secs) = (seconds / 3600, (seconds % 3600) / 60, seconds % 60);
    match (hours, minutes) {
        (0, 0) => format!("{secs}s"),
        (0, _) => format!("{minutes}m{secs}s"),
        _ => format!("{hours}h{minutes}m{secs}s"),
    }
}

pub(crate) fn format_timestamp(timestamp: Timestamp) -> String {
    to_local(timestamp).strftime("%b %-d, %Y %H:%M").to_string()
}

pub(crate) fn format_timestamp_long(timestamp: Timestamp) -> String {
    to_local(timestamp)
        .strftime("%b %-d, %Y %H:%M:%S")
        .to_string()
}

fn to_local(timestamp: Timestamp) -> ZonedDateTime {
    timestamp.to_zoned_datetime(jiff::tz::TimeZone::system())
}

/// Aggregate history totals: bytes freed overall and within the last 7 and 30
/// days.
pub(crate) struct StatsTotals {
    pub total: u64,
    pub last7: u64,
    pub last30: u64,
}

pub(crate) fn stats_totals<'a>(
    runs: impl IntoIterator<Item = &'a ExecResult>,
    now: Timestamp,
) -> StatsTotals {
    const DAY: i64 = 24 * 60 * 60;
    let cutoff7 = now - jiff::SignedDuration::from_secs(7 * DAY);
    let cutoff30 = now - jiff::SignedDuration::from_secs(30 * DAY);

    let mut totals = StatsTotals {
        total: 0,
        last7: 0,
        last30: 0,
    };
    for result in runs {
        totals.total += result.freed();
        let ts = result.run_timestamp();
        if ts > cutoff7 {
            totals.last7 += result.freed();
        }
        if ts > cutoff30 {
            totals.last30 += result.freed();
        }
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::strings::ENGLISH;
    use cleaner_core::{Group, GroupResult, Options, PathError};

    fn group(app: &str, label: &str, bytes: u64, on: bool) -> Group {
        Group {
            bytes,
            on,
            ..Group::new(app, label)
        }
    }

    /// A group carrying a matched path — never an [`is_empty_target`] even at
    /// zero bytes (the empty-folders case).
    fn group_with_path(app: &str, label: &str, bytes: u64) -> Group {
        Group {
            targets: vec![cleaner_core::Target::whole(
                std::path::PathBuf::from(r"C:\some\path"),
                0,
            )],
            ..group(app, label, bytes, true)
        }
    }

    /// Every category, every item (empty targets included) — the common view.
    fn all_categories(plan: &Plan, search: &str, sort: SortMode) -> Vec<CategoryView> {
        visible_categories(
            &ENGLISH,
            plan,
            &ViewFilter {
                category: None,
                search,
                sort,
                show_empty: true,
            },
        )
    }

    fn sample_plan() -> Plan {
        let mut plan = Plan {
            groups: vec![
                group("Chrome", "all profiles cache", 500, true),
                group("npm", "package cache", 2000, true),
                group("Notion", "cache", 100, false),
                group("Empty folders", r"AppData\Local", 0, false),
                group("Windows", "Temp folder", 9000, true),
            ],
            ..Plan::default()
        };
        plan.recompute_totals();
        plan
    }

    #[test]
    fn category_mapping_places_apps_in_expected_sections() {
        let label = |app: &str| category_of(app).label(&ENGLISH);
        assert_eq!(label("Chrome"), "Browsers");
        assert_eq!(label("Teams (new)"), "Chat");
        assert_eq!(label("Go modules"), "Development");
        assert_eq!(label("osu! (lazer)"), "Gaming");
        assert_eq!(label("OBS Studio"), "Media");
        assert_eq!(label("Windows Error Reporting"), "System");
        assert_eq!(label("Blender"), "Creative");
        assert_eq!(label("Empty folders"), "Empty folders");
        assert_eq!(label("Vortex"), "Gaming");
        assert_eq!(label("Razer Synapse"), "System");
        for app in ["Notion", "Obsidian", "qBittorrent"] {
            assert_eq!(label(app), "Other", "{app}");
        }
        for app in [
            "Chrome Beta",
            "Chrome Dev",
            "Chrome Canary",
            "Chrome for Testing",
            "Chromium",
            "Opera GX",
        ] {
            assert_eq!(label(app), "Browsers", "{app}");
        }
        assert_eq!(label("Thunderbird"), "Chat");
        for app in [
            "Cursor",
            "VSCodium",
            "GitHub Desktop",
            "Postman",
            "Android Studio",
            "uv",
            "Bun",
            "Cypress",
            "Playwright",
        ] {
            assert_eq!(label(app), "Development", "{app}");
        }
        for app in ["Riot Client", "Minecraft", "Roblox"] {
            assert_eq!(label(app), "Gaming", "{app}");
        }
        assert_eq!(label("PowerToys"), "System");
        // Apps added from a real install; without a row each lands in "Other".
        assert_eq!(label("DLSS Updater"), "Gaming");
        assert_eq!(label("Cloudflare WARP"), "System");
        assert_eq!(label("VLC"), "Media");
    }

    #[test]
    fn category_of_maps_apps_to_enum() {
        assert_eq!(category_of("Chrome"), Category::Browsers);
        assert_eq!(category_of("Discord"), Category::Chat);
        assert_eq!(category_of("Cargo"), Category::Development);
        assert_eq!(category_of("Steam"), Category::Gaming);
        assert_eq!(category_of("Spotify"), Category::Media);
        assert_eq!(category_of("NVIDIA"), Category::System);
        assert_eq!(category_of("Figma"), Category::Creative);
        assert_eq!(category_of("Empty folders"), Category::EmptyFolders);
        assert_eq!(category_of("qBittorrent"), Category::Other);
    }

    #[test]
    fn summaries_count_apps_and_bytes_in_enum_order() {
        let plan = sample_plan();
        let summaries = category_summaries(&plan);
        let shape: Vec<(Category, usize, u64)> = summaries
            .iter()
            .map(|s| (s.category, s.apps, s.bytes))
            .collect();
        assert_eq!(
            shape,
            vec![
                (Category::Browsers, 1, 500),
                (Category::Development, 1, 2000),
                (Category::System, 1, 9000),
                (Category::EmptyFolders, 1, 0),
                (Category::Other, 1, 100),
            ]
        );
    }

    #[test]
    fn empty_target_count_and_overview() {
        let plan = sample_plan();
        // Only the paths-less zero-byte "Empty folders" group is an empty target.
        assert_eq!(empty_target_count(&plan), 1);
        assert_eq!(plan_overview(&plan), (5, 5, 11_600));
    }

    #[test]
    fn show_empty_hides_empty_targets_but_keeps_empty_folder_paths() {
        let plan = Plan {
            groups: vec![
                group("Chrome", "cache", 500, true),
                // Zero bytes and no paths: the target is missing entirely.
                group("Edge", "cache", 0, true),
                // Zero bytes with matched paths (e.g. a just-cleaned cache):
                // still an empty target, nothing worth freeing.
                group_with_path("Opera", "cache", 0),
                // Zero bytes but the matched empty folders ARE the payload —
                // this group must stay visible.
                group_with_path("Empty folders", r"AppData\Local", 0),
            ],
            ..Plan::default()
        };

        let hidden = visible_categories(
            &ENGLISH,
            &plan,
            &ViewFilter {
                category: None,
                search: "",
                sort: SortMode::Name,
                show_empty: false,
            },
        );
        let names: Vec<&str> = hidden.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, vec!["Browsers", "Empty folders"]);
        // Edge and Opera (empty targets) are hidden; only Chrome remains.
        assert_eq!(hidden[0].apps.len(), 1);
        assert_eq!(hidden[0].apps[0].app, "Chrome");

        let shown = visible_categories(
            &ENGLISH,
            &plan,
            &ViewFilter {
                category: None,
                search: "",
                sort: SortMode::Name,
                show_empty: true,
            },
        );
        // Edge and Opera reappear once empty targets are shown.
        assert_eq!(
            shown[0].apps.len(),
            3,
            "browsers reappear with empty targets"
        );
    }

    #[test]
    fn view_filter_restricts_to_one_category() {
        let plan = sample_plan();
        let only = visible_categories(
            &ENGLISH,
            &plan,
            &ViewFilter {
                category: Some(Category::System),
                search: "",
                sort: SortMode::Name,
                show_empty: true,
            },
        );
        assert_eq!(only.len(), 1);
        assert_eq!(only[0].category, Category::System);
        assert_eq!(only[0].apps[0].app, "Windows");
    }

    #[test]
    fn categorized_groups_sort_by_name_and_by_size() {
        let plan = sample_plan();
        let by_name = all_categories(&plan, "", SortMode::Name);
        let names: Vec<&str> = by_name.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "Browsers",
                "Development",
                "Empty folders",
                "Other",
                "System"
            ]
        );

        let by_size = all_categories(&plan, "", SortMode::SizeDesc);
        assert_eq!(by_size[0].name, "System");
        assert_eq!(by_size[0].bytes, 9000);
    }

    #[test]
    fn filter_matches_app_and_label() {
        let plan = sample_plan();
        let filtered = all_categories(&plan, "package", SortMode::Name);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].apps[0].app, "npm");

        let filtered = all_categories(&plan, "CHROME", SortMode::Name);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "Browsers");

        assert!(all_categories(&plan, "zzz", SortMode::Name).is_empty());
    }

    #[test]
    fn filter_totals_only_include_visible_items() {
        let plan = Plan {
            groups: vec![
                group("Chrome", "profile cache", 500, true),
                group("Chrome", "GPU cache", 1500, true),
                group("Edge", "profile cache", 2000, true),
            ],
            ..Plan::default()
        };

        let filtered = all_categories(&plan, "GPU", SortMode::SizeDesc);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].bytes, 1500);
        assert_eq!(filtered[0].apps.len(), 1);
        assert_eq!(filtered[0].apps[0].bytes, 1500);
        assert_eq!(filtered[0].apps[0].indices, vec![1]);
    }

    #[test]
    fn selection_summary_recomputes_totals() {
        let mut plan = sample_plan();
        plan.groups[0].on = false;
        let (selection, savings) = cache_selection_summary(&ENGLISH, &mut plan);
        assert_eq!(selection, "2 items selected");
        assert_eq!(savings, "Est. savings: 10.74 KB");
        assert_eq!(plan.selected, 2);

        for g in &mut plan.groups {
            g.on = false;
        }
        let (selection, savings) = cache_selection_summary(&ENGLISH, &mut plan);
        assert_eq!(selection, "0 items selected");
        assert_eq!(savings, "");
    }

    fn sample_result(errors: usize) -> ExecResult {
        let mut result = ExecResult::begin(&Plan::default(), Options::default());
        result.total_selected = 3;
        result.total_bytes = 1024;
        result.freed_bytes = Some(1024);
        result.duration_ms = 2500;
        result.error_count = errors;
        result.groups = vec![
            GroupResult {
                app: "Chrome".into(),
                label: "cache".into(),
                errors: Vec::new(),
                bytes: 1024,
                freed: Some(1024),
                skipped: None,
                paths_attempted: 2,
                paths_failed: 0,
                stopped: false,
                not_recycled: 0,
                recycle_bin_off: false,
            },
            GroupResult {
                app: "npm".into(),
                label: "cache".into(),
                errors: (0..errors)
                    .map(|i| PathError {
                        path: format!("/p{i}"),
                        error: "locked".into(),
                    })
                    .collect(),
                bytes: 0,
                freed: Some(0),
                skipped: None,
                paths_attempted: errors + 1,
                paths_failed: errors,
                stopped: false,
                not_recycled: 0,
                recycle_bin_off: false,
            },
        ];
        result
    }

    #[test]
    fn result_summary_reports_errors() {
        let (headline, summary) = cleanup_result_summary(&ENGLISH, &sample_result(0));
        assert_eq!(headline, "Cleanup complete");
        assert_eq!(
            summary,
            "3 items cleaned  |  est. 1.00 KB freed  |  3s  |  0 errors"
        );

        let (headline, _) = cleanup_result_summary(&ENGLISH, &sample_result(2));
        assert_eq!(headline, "Cleanup finished with errors");

        let mut stopped = sample_result(2);
        stopped.stopped = true;
        let (headline, summary) = cleanup_result_summary(&ENGLISH, &stopped);
        assert_eq!(headline, "Cleanup stopped");
        assert!(
            summary.starts_with("2 items cleaned  |"),
            "a stopped run counts the targets it reached, not all it was given: {summary}"
        );
    }

    #[test]
    fn a_target_stop_reached_first_is_neither_cleaned_nor_skipped() {
        let mut result = sample_result(0);
        result.total_selected = 2;
        result.stopped = true;
        result.groups[1].paths_attempted = 0;
        result.groups[1].stopped = true;
        let (_, summary) = cleanup_result_summary(&ENGLISH, &result);
        assert_eq!(
            summary,
            "1 item cleaned  |  est. 1.00 KB freed  |  3s  |  0 errors"
        );
    }

    #[test]
    fn result_summary_leaves_skipped_targets_out_of_the_cleaned_count() {
        let mut result = sample_result(0);
        result.total_selected = 2;
        result.groups[1].skipped = Some("Discord.exe is running".into());
        let (_, summary) = cleanup_result_summary(&ENGLISH, &result);
        assert_eq!(
            summary,
            "1 item cleaned  |  1 skipped  |  est. 1.00 KB freed  |  3s  |  0 errors"
        );
    }

    #[test]
    fn stats_totals_window_by_age() {
        let now = Timestamp::now();
        let day = jiff::SignedDuration::from_secs(24 * 60 * 60);

        let mut recent = sample_result(0);
        recent.finished_at = now - day;
        recent.freed_bytes = Some(100);
        let mut old = sample_result(0);
        old.finished_at = now - day * 10;
        old.freed_bytes = Some(1000);
        let mut ancient = sample_result(0);
        ancient.finished_at = now - day * 40;
        ancient.freed_bytes = Some(10000);

        let totals = stats_totals([&recent, &old, &ancient], now);
        assert_eq!(totals.total, 11_100);
        assert_eq!(totals.last7, 100);
        assert_eq!(totals.last30, 1_100);
    }

    #[test]
    fn grid_columns_fit_the_width_within_bounds() {
        // Too narrow for even one card still gives one column.
        assert_eq!(grid_columns(0.0, 420.0, 8.0, 4), 1);
        assert_eq!(grid_columns(300.0, 420.0, 8.0, 4), 1);
        assert_eq!(grid_columns(f32::NAN, 420.0, 8.0, 4), 1);
        // Two cards and the gap between them need exactly 848.
        assert_eq!(grid_columns(847.0, 420.0, 8.0, 4), 1);
        assert_eq!(grid_columns(848.0, 420.0, 8.0, 4), 2);
        assert_eq!(grid_columns(1300.0, 420.0, 8.0, 4), 3);
        // A very wide pane stops at the cap.
        assert_eq!(grid_columns(5000.0, 420.0, 8.0, 4), 4);
        assert_eq!(grid_columns(5000.0, 420.0, 8.0, 0), 1);
    }

    #[test]
    fn card_rows_count_the_header_only_for_several_targets() {
        let app = |n: usize| AppView {
            app: "App".into(),
            indices: (0..n).collect(),
            bytes: 0,
        };
        assert_eq!(app(1).card_rows(), 1);
        assert_eq!(app(3).card_rows(), 4);
    }

    #[test]
    fn pack_columns_fills_the_shortest_column() {
        // Equal heights fill row by row.
        assert_eq!(
            pack_columns(&[1, 1, 1, 1, 1], 2),
            vec![vec![0, 2, 4], vec![1, 3]]
        );
        // A card beside a tall one goes under the short one, not to a new row.
        assert_eq!(pack_columns(&[1, 4, 1, 1], 2), vec![vec![0, 2, 3], vec![1]]);
        // More columns than cards leaves the rest empty.
        assert_eq!(pack_columns(&[2], 3), vec![vec![0], vec![], vec![]]);
        assert_eq!(pack_columns(&[1, 1], 0), vec![vec![0, 1]]);
    }

    #[test]
    fn saved_selection_restores_by_app_and_label() {
        let mut plan = sample_plan();
        plan.groups
            .push(group_with_path("Empty folders", "temp", 10));
        let mut keys = remembered_keys(&plan, &[]);
        assert_eq!(
            keys,
            vec![
                ("Chrome".to_owned(), "all profiles cache".to_owned()),
                ("npm".to_owned(), "package cache".to_owned()),
                ("Windows".to_owned(), "Temp folder".to_owned()),
            ],
            "an empty-folder group is selected here but never stored"
        );

        for g in &mut plan.groups {
            g.on = false;
        }
        // Feed the empty-folder key in anyway: a restore at launch must leave
        // it unchecked even when something put it in the stored set.
        keys.push(("Empty folders".to_owned(), "temp".to_owned()));
        apply_saved_selection(&mut plan, &keys, EmptyFolderRows::Leave);
        let on: Vec<&str> = plan
            .groups
            .iter()
            .filter(|g| g.on)
            .map(|g| g.app.as_str())
            .collect();
        // Empty-folder removal stays opt-in, so it is not restored.
        assert_eq!(on, vec!["Chrome", "npm", "Windows"]);
        assert_eq!(plan.selected, 3);
    }

    #[test]
    fn a_preset_holds_empty_folder_rows_and_picking_it_checks_them() {
        let mut plan = sample_plan();
        plan.groups
            .push(group_with_path("Empty folders", "ProgramData", 0));
        let keys = selected_keys(&plan);
        assert!(
            keys.contains(&("Empty folders".to_owned(), "ProgramData".to_owned())),
            "a preset saves the empty-folder row with the rest"
        );
        assert!(
            !remembered_keys(&plan, &[])
                .iter()
                .any(|(app, _)| app == "Empty folders"),
            "the last selection never keeps one"
        );

        for g in &mut plan.groups {
            g.on = false;
        }
        apply_saved_selection(&mut plan, &keys, EmptyFolderRows::Check);
        assert!(plan.groups.last().is_some_and(|g| g.on));

        apply_saved_selection(&mut plan, &keys, EmptyFolderRows::Leave);
        assert!(plan.groups.last().is_some_and(|g| !g.on));
        assert_eq!(plan.selected, keys.len() - 1);
    }

    #[test]
    fn a_presets_contents_match_what_picking_it_checks() {
        let mut plan = Plan {
            groups: vec![
                group("Chrome", "cache", 500, false),
                group("Edge", "cache", 0, false),
                Group {
                    running: Some("Discord.exe".to_owned()),
                    ..group("Discord", "Cache", 500, false)
                },
                group_with_path("Firefox", "cache", 0),
                group_with_path("Empty folders", "ProgramData", 0),
            ],
            ..Plan::default()
        };
        let key = |app: &str, label: &str| (app.to_owned(), label.to_owned());
        let keys = vec![
            key("Vivaldi", "cache"),
            key("Edge", "cache"),
            key("Empty folders", r"AppData\Roaming"),
            key("Discord", "Cache"),
            key("Firefox", "cache"),
            key("Chrome", "cache"),
            key("Empty folders", "ProgramData"),
        ];
        let listed: Vec<(&str, PresetTargetStatus)> = preset_targets(&plan, &keys)
            .into_iter()
            .map(|(key, status)| (key.0.as_str(), status))
            .collect();
        assert_eq!(
            listed,
            vec![
                ("Chrome", PresetTargetStatus::Checks),
                ("Empty folders", PresetTargetStatus::Checks),
                ("Discord", PresetTargetStatus::Running),
                ("Edge", PresetTargetStatus::NothingNow),
                ("Firefox", PresetTargetStatus::NothingNow),
                ("Empty folders", PresetTargetStatus::NoEmptyFolders),
                ("Vivaldi", PresetTargetStatus::Gone),
            ]
        );

        apply_saved_selection(&mut plan, &keys, EmptyFolderRows::Check);
        let checked: Vec<&str> = plan
            .groups
            .iter()
            .filter(|g| g.on)
            .map(|g| g.app.as_str())
            .collect();
        assert_eq!(checked, vec!["Chrome", "Empty folders"]);
    }

    #[test]
    fn an_empty_folder_row_lists_the_top_of_each_subtree() {
        let target = |path: &str| cleaner_core::Target::whole(std::path::PathBuf::from(path), 0);
        let group = Group {
            targets: vec![
                target("/local/A/inner/deep"),
                target("/local/A/inner"),
                target("/local/A"),
                target("/local/B"),
            ],
            ..Group::new("Empty folders", r"AppData\Local")
        };
        assert_eq!(
            empty_folder_tops(&group),
            vec![
                std::path::Path::new("/local/A"),
                std::path::Path::new("/local/B")
            ]
        );
    }

    #[test]
    fn updating_a_preset_keeps_the_targets_this_scan_could_not_offer() {
        let key = |app: &str, label: &str| (app.to_owned(), label.to_owned());
        let mut plan = Plan {
            groups: vec![
                group("Chrome", "cache", 500, false),
                group("Edge", "cache", 0, false),
                Group {
                    running: Some("Discord.exe".to_owned()),
                    ..group("Discord", "Cache", 500, false)
                },
                group("Firefox", "cache", 300, false),
                group_with_path("Empty folders", r"AppData\Local", 0),
            ],
            ..Plan::default()
        };
        let preset = vec![
            key("Edge", "cache"),
            key("Discord", "Cache"),
            key("Vivaldi", "cache"),
            key("Firefox", "cache"),
            key("Empty folders", "ProgramData"),
        ];
        apply_saved_selection(&mut plan, &preset, EmptyFolderRows::Check);
        // The user clears Firefox, and ticks Chrome and an empty-folder row,
        // before pressing Update.
        plan.groups[3].on = false;
        plan.groups[0].on = true;
        plan.groups[4].on = true;
        assert_eq!(
            updated_keys(&plan, &preset),
            vec![
                key("Chrome", "cache"),
                key("Empty folders", r"AppData\Local"),
                key("Edge", "cache"),
                key("Discord", "Cache"),
                key("Vivaldi", "cache"),
                key("Empty folders", "ProgramData"),
            ],
            "an empty, running, missing, or folderless target stays; a cleared one goes"
        );
    }

    #[test]
    fn an_empty_target_stays_unselected_but_stays_remembered() {
        let mut plan = Plan {
            groups: vec![
                group("Chrome", "cache", 500, false),
                // Nothing to clean: a fresh scan would not select it either.
                group("Edge", "cache", 0, false),
            ],
            ..Plan::default()
        };
        let keys = vec![
            ("Chrome".to_owned(), "cache".to_owned()),
            ("Edge".to_owned(), "cache".to_owned()),
            // An app that is no longer installed.
            ("Vivaldi".to_owned(), "cache".to_owned()),
        ];

        apply_saved_selection(&mut plan, &keys, EmptyFolderRows::Leave);
        assert!(plan.groups[0].on);
        assert!(
            !plan.groups[1].on,
            "an empty target is not selected for you"
        );
        assert_eq!(plan.selected, 1);

        // Both keys this run could not ask about survive the save.
        assert_eq!(remembered_keys(&plan, &keys), keys);
    }

    #[test]
    fn a_target_empty_for_one_run_comes_back_the_run_it_has_data() {
        // Run 1: the user selects Chrome's cache and quits.
        let mut first = Plan {
            groups: vec![group("Chrome", "cache", 500, true)],
            ..Plan::default()
        };
        first.recompute_totals();
        let stored = remembered_keys(&first, &[]);
        assert_eq!(stored, vec![("Chrome".to_owned(), "cache".to_owned())]);

        // Run 2: the cache is empty, so the scan has nothing to offer.
        let mut second = Plan {
            groups: vec![group("Chrome", "cache", 0, false)],
            ..Plan::default()
        };
        apply_saved_selection(&mut second, &stored, EmptyFolderRows::Leave);
        assert!(!second.groups[0].on);
        let stored = remembered_keys(&second, &stored);
        assert_eq!(
            stored,
            vec![("Chrome".to_owned(), "cache".to_owned())],
            "the key outlives the run that could not offer it"
        );

        // Run 3: the cache has data again, so the choice from run 1 applies.
        let mut third = Plan {
            groups: vec![group("Chrome", "cache", 700, false)],
            ..Plan::default()
        };
        apply_saved_selection(&mut third, &stored, EmptyFolderRows::Leave);
        assert!(third.groups[0].on);
        assert_eq!(third.selected, 1);
    }

    #[test]
    fn the_cleanup_question_counts_only_checked_empty_folders() {
        let mut local = group_with_path(EMPTY_FOLDERS_APP, r"AppData\Local", 0);
        local.targets.push(local.targets[0].clone());
        let roaming = Group {
            on: false,
            ..group_with_path(EMPTY_FOLDERS_APP, r"AppData\Roaming", 0)
        };
        let plan = Plan {
            groups: vec![local, roaming, group_with_path("Chrome", "cache", 100)],
            ..Plan::default()
        };
        assert_eq!(checked_empty_folders(&plan), 2);
        assert!(ENGLISH.confirm_empty_folders(2).contains("2 empty folders"));
    }

    #[test]
    fn an_empty_target_that_could_not_be_read_stays_in_view() {
        let mut unreadable = group("Windows", "Prefetch data", 0, false);
        unreadable.errs.push("could not read Prefetch".to_owned());
        let plan = Plan {
            groups: vec![group("Windows", "Temp files", 0, false), unreadable],
            ..Plan::default()
        };
        assert_eq!(empty_target_count(&plan), 1);
        let filter = ViewFilter {
            category: None,
            search: "",
            sort: SortMode::Name,
            show_empty: false,
        };
        let categories = visible_categories(&ENGLISH, &plan, &filter);
        assert_eq!(categories[0].apps[0].indices, [1]);
        assert!(
            !takes_select_all(&plan.groups[1]),
            "select-all leaves it out, since cleaning it would only fail"
        );
        assert!(takes_select_all(&plan.groups[0]));

        // Select-all leaves it as it was, so a hand-checked one stays checked.
        let mut checked = plan.groups[1].clone();
        assert!(!select_all_result(&checked, true));
        checked.on = true;
        assert!(select_all_result(&checked, true));
        assert!(!select_all_result(&checked, false));
    }

    #[test]
    fn targets_keep_the_catalog_order_within_an_app() {
        let plan = Plan {
            groups: vec![
                group("Chrome", "Profile cache", 10, false),
                group("Chrome", "Profile cache (Beta)", 500, false),
                group("Chrome", "Profile cache (Dev)", 50, false),
            ],
            ..Plan::default()
        };
        for sort in [SortMode::Name, SortMode::SizeDesc, SortMode::SizeAsc] {
            let categories = all_categories(&plan, "", sort);
            assert_eq!(categories[0].apps[0].indices, [0, 1, 2]);
        }
    }

    #[test]
    fn a_running_target_stays_unselected_but_stays_remembered() {
        let mut plan = Plan {
            groups: vec![
                group("Chrome", "cache", 500, false),
                Group {
                    running: Some("Discord.exe".to_owned()),
                    ..group("Discord", "Cache", 500, false)
                },
            ],
            ..Plan::default()
        };
        let keys = vec![
            ("Chrome".to_owned(), "cache".to_owned()),
            ("Discord".to_owned(), "Cache".to_owned()),
        ];

        apply_saved_selection(&mut plan, &keys, EmptyFolderRows::Leave);
        assert!(plan.groups[0].on);
        assert!(
            !plan.groups[1].on,
            "a target whose program is open is not selected for you"
        );
        assert_eq!(plan.selected, 1);
        assert_eq!(
            remembered_keys(&plan, &keys),
            keys,
            "the key comes back the run the program is closed"
        );
    }

    #[test]
    fn unselecting_an_offered_target_forgets_it() {
        let plan = Plan {
            groups: vec![group("Chrome", "cache", 500, false)],
            ..Plan::default()
        };
        let stored = vec![("Chrome".to_owned(), "cache".to_owned())];
        assert!(
            remembered_keys(&plan, &stored).is_empty(),
            "the user saw the target and cleared it, so that is the answer"
        );
    }

    #[test]
    fn duration_formatting() {
        assert_eq!(format_duration(0), "--");
        assert_eq!(format_duration(-5), "--");
        assert_eq!(format_duration(1400), "1s");
        assert_eq!(format_duration(65_000), "1m5s");
        assert_eq!(format_duration(3_660_000), "1h1m0s");
    }
}
