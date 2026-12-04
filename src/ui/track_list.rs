//! Reusable DTK-styled track table.

use std::{collections::HashSet, rc::Rc, sync::Arc};

use dtk_gpui::theme::Palette;
use gpui_kit::{
    App, ClickEvent, Div, Image, IntoElement, MouseButton, Pixels, Point, SharedString, Window, div,
    prelude::*, px,
};

use crate::{
    i18n::tr,
    services::api::TrackResponse,
    ui::{icons::IconName, strings, theme},
};

use super::icons;

pub type PlayHandler = Rc<dyn Fn(TrackResponse, &mut Window, &mut App) + 'static>;
pub type MenuHandler = Rc<dyn Fn(TrackResponse, Point<Pixels>, &mut Window, &mut App) + 'static>;

/// A column the track table can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackColumn {
    Index,
    Cover,
    Title,
    Artist,
    Album,
    Genre,
    Year,
    Duration,
}

impl TrackColumn {
    pub const ALL: [Self; 8] = [
        Self::Index,
        Self::Cover,
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::Genre,
        Self::Year,
        Self::Duration,
    ];

    /// Title and length are structural and cannot be hidden.
    pub fn always_visible(self) -> bool {
        matches!(self, Self::Title | Self::Duration)
    }

    pub fn label(self) -> SharedString {
        match self {
            Self::Index => "#".into(),
            Self::Cover => tr("Cover", "封面").into(),
            Self::Title => tr("Title", "标题").into(),
            Self::Artist => strings::artist().into(),
            Self::Album => strings::album().into(),
            Self::Genre => strings::genre().into(),
            Self::Year => strings::year().into(),
            Self::Duration => tr("Length", "长度").into(),
        }
    }
}

/// Visibility state of the optional metadata columns.
#[derive(Clone, Copy, Debug)]
pub struct TrackColumns {
    pub index: bool,
    pub cover: bool,
    pub artist: bool,
    pub album: bool,
    pub genre: bool,
    pub year: bool,
}

impl Default for TrackColumns {
    fn default() -> Self {
        Self {
            index: true,
            cover: true,
            artist: true,
            album: true,
            genre: true,
            year: true,
        }
    }
}

impl TrackColumns {
    /// Title, artist, length and index only — used by lists that are not
    /// detail track tables (home sections, search results, the songs page).
    pub fn compact() -> Self {
        Self {
            index: true,
            cover: false,
            artist: true,
            album: false,
            genre: false,
            year: false,
        }
    }

    pub fn visible(self, column: TrackColumn) -> bool {
        match column {
            TrackColumn::Index => self.index,
            TrackColumn::Cover => self.cover,
            TrackColumn::Title | TrackColumn::Duration => true,
            TrackColumn::Artist => self.artist,
            TrackColumn::Album => self.album,
            TrackColumn::Genre => self.genre,
            TrackColumn::Year => self.year,
        }
    }

    pub fn toggle(&mut self, column: TrackColumn) {
        let slot = match column {
            TrackColumn::Index => Some(&mut self.index),
            TrackColumn::Cover => Some(&mut self.cover),
            TrackColumn::Artist => Some(&mut self.artist),
            TrackColumn::Album => Some(&mut self.album),
            TrackColumn::Genre => Some(&mut self.genre),
            TrackColumn::Year => Some(&mut self.year),
            TrackColumn::Title | TrackColumn::Duration => None,
        };
        if let Some(slot) = slot {
            *slot = !*slot;
        }
    }
}

/// Case-insensitive title/artist/album/genre match used by the list filters.
pub fn track_matches(track: &TrackResponse, needle: &str) -> bool {
    [
        track.title.as_deref(),
        track.artist.as_deref(),
        track.album.as_deref(),
        track.genre.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|value| value.to_lowercase().contains(needle))
}

/// Filters by title/artist/album/genre, preserving the source order.
pub fn filter_tracks(tracks: &[TrackResponse], needle: &str) -> Vec<TrackResponse> {
    let needle = needle.trim().to_lowercase();
    tracks
        .iter()
        .filter(|track| needle.is_empty() || track_matches(track, &needle))
        .cloned()
        .collect()
}

/// Track count, duration, distinct artists and distinct albums for a playlist
/// header.
pub fn playlist_stat_labels(tracks: &[TrackResponse]) -> Vec<String> {
    let mut artists = HashSet::new();
    let mut albums = HashSet::new();
    for track in tracks {
        if let Some(key) = entity_key(track.artist_id.as_deref(), track.artist.as_deref()) {
            artists.insert(key);
        }
        if let Some(key) = entity_key(track.album_id.as_deref(), track.album.as_deref()) {
            albums.insert(key);
        }
    }
    let duration_ms = tracks
        .iter()
        .filter_map(|track| track.duration_ms)
        .sum::<i64>()
        .max(0);
    let duration = theme::format_duration(std::time::Duration::from_millis(duration_ms as u64));
    if crate::i18n::is_simplified_chinese() {
        vec![
            format!("{} 首曲目", tracks.len()),
            duration,
            format!("{} 位艺人", artists.len()),
            format!("{} 张专辑", albums.len()),
        ]
    } else {
        vec![
            format!(
                "{} {}",
                tracks.len(),
                if tracks.len() == 1 { "track" } else { "tracks" }
            ),
            duration,
            format!(
                "{} {}",
                artists.len(),
                if artists.len() == 1 {
                    "artist"
                } else {
                    "artists"
                }
            ),
            format!(
                "{} {}",
                albums.len(),
                if albums.len() == 1 { "album" } else { "albums" }
            ),
        ]
    }
}

/// Prefers the stable id, falling back to a case-insensitive name.
fn entity_key(id: Option<&str>, name: Option<&str>) -> Option<String> {
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        return Some(format!("id:{id}"));
    }
    name.map(str::trim)
        .filter(|name| !name.is_empty())
        .map(|name| format!("name:{}", name.to_lowercase()))
}

/// Resolves the cover thumbnail shown in the table's cover column.
pub type CoverLookup = Rc<dyn Fn(&TrackResponse) -> Option<Arc<Image>>>;

pub struct TrackTable<'a> {
    tracks: &'a [TrackResponse],
    current_id: Option<&'a str>,
    columns: TrackColumns,
    id_prefix: SharedString,
    on_play: PlayHandler,
    on_menu: MenuHandler,
    cover: Option<CoverLookup>,
}

impl<'a> TrackTable<'a> {
    pub fn new(
        tracks: &'a [TrackResponse],
        current_id: Option<&'a str>,
        on_play: PlayHandler,
        on_menu: MenuHandler,
    ) -> Self {
        Self {
            tracks,
            current_id,
            columns: TrackColumns::default(),
            id_prefix: SharedString::from("track"),
            on_play,
            on_menu,
            cover: None,
        }
    }

    pub fn show_album(mut self, show: bool) -> Self {
        self.columns.album = show;
        self
    }

    pub fn show_index(mut self, show: bool) -> Self {
        self.columns.index = show;
        self
    }

    /// Applies the user-selected column visibility.
    pub fn columns(mut self, columns: TrackColumns) -> Self {
        self.columns = columns;
        self
    }

    /// Supplies the thumbnail lookup used by the cover column.
    pub fn cover_lookup(mut self, lookup: CoverLookup) -> Self {
        self.cover = Some(lookup);
        self
    }

    /// Prefixes the element ids so several tables can coexist in one page.
    pub fn id_prefix(mut self, prefix: impl Into<SharedString>) -> Self {
        self.id_prefix = prefix.into();
        self
    }

    pub fn render(&self, p: &Palette) -> Div {
        let mut list = div().w_full().flex().flex_col();
        list = list.child(header(p, self.columns));
        for (index, track) in self.tracks.iter().enumerate() {
            let cover = self
                .cover
                .as_ref()
                .and_then(|lookup| lookup(track));
            list = list.child(row(
                index,
                track,
                self.current_id,
                self.columns,
                cover,
                &self.id_prefix,
                p,
                self.on_play.clone(),
                self.on_menu.clone(),
            ));
        }
        list
    }
}

fn header(p: &Palette, columns: TrackColumns) -> Div {
    div()
        .h(px(34.))
        .px(px(10.))
        .flex()
        .items_center()
        .border_b_1()
        .border_color(theme::separator(p))
        .text_size(px(12.))
        .text_color(theme::muted(p))
        .when(columns.index, |header| {
            header.child(div().w(px(34.)).flex_shrink_0().child("#"))
        })
        .when(columns.cover, |header| {
            header.child(div().w(px(42.)).flex_shrink_0().child(tr("Cover", "封面")))
        })
        .child(div().flex_1().min_w_0().child(tr("Title", "标题")))
        .when(columns.artist, |header| {
            header.child(div().w(px(160.)).px(px(10.)).child(strings::artist()))
        })
        .when(columns.album, |header| {
            header.child(div().w(px(180.)).px(px(10.)).child(strings::album()))
        })
        .when(columns.genre, |header| {
            header.child(div().w(px(110.)).px(px(10.)).child(strings::genre()))
        })
        .when(columns.year, |header| {
            header.child(div().w(px(60.)).px(px(10.)).child(strings::year()))
        })
        .child(
            div()
                .w(px(64.))
                .flex_shrink_0()
                .text_align(gpui_kit::TextAlign::Right)
                .child(tr("Length", "长度")),
        )
        .child(div().w(px(36.)).flex_shrink_0())
}

#[allow(clippy::too_many_arguments)]
fn row(
    index: usize,
    track: &TrackResponse,
    current_id: Option<&str>,
    columns: TrackColumns,
    cover: Option<Arc<Image>>,
    id_prefix: &SharedString,
    p: &Palette,
    on_play: PlayHandler,
    on_menu: MenuHandler,
) -> impl IntoElement {
    let track = track.clone();
    let title: SharedString = track
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| strings::untitled())
        .to_owned()
        .into();
    let artist: SharedString = track
        .artist
        .as_deref()
        .filter(|artist| !artist.trim().is_empty())
        .unwrap_or_else(|| strings::unknown_artist())
        .to_owned()
        .into();
    let album: SharedString = track
        .album
        .as_deref()
        .filter(|album| !album.trim().is_empty())
        .unwrap_or("—")
        .to_owned()
        .into();
    let genre: SharedString = track
        .genre
        .as_deref()
        .filter(|genre| !genre.trim().is_empty())
        .unwrap_or("—")
        .to_owned()
        .into();
    let year: SharedString = track
        .release_year
        .map(|year| year.to_string())
        .unwrap_or_else(|| "—".to_owned())
        .into();
    let duration = theme::format_millis(track.duration_ms);

    let playing = current_id.is_some_and(|id| id == track.id);
    let hover = theme::hover_background(p);
    let accent = theme::accent(p);
    let text = if playing { accent } else { theme::text(p) };
    let muted = theme::muted(p);

    let play_track = track.clone();
    let menu_track = track.clone();
    let more_track = track.clone();
    let play = on_play.clone();
    let more = on_menu.clone();
    let row_id = SharedString::from(format!("{id_prefix}-row-{index}"));
    let more_id = SharedString::from(format!("{id_prefix}-more-{index}"));
    let row_group = SharedString::from(format!("{id_prefix}-track-row-{index}"));

    div()
        .id(row_id)
        .group(row_group.clone())
        .relative()
        .h(px(40.))
        .px(px(10.))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(px(13.))
        .hover(move |row| row.bg(hover))
        .on_click(move |_: &ClickEvent, window, cx| play(play_track.clone(), window, cx))
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            more(menu_track.clone(), event.position, window, cx);
        })
        .when(columns.index, |row| {
            row.child(
                div()
                    .w(px(34.))
                    .flex_shrink_0()
                    .text_color(if playing { accent } else { muted })
                    .when(playing, |cell| {
                        cell.child(icons::icon(IconName::Volume2, 14., accent))
                    })
                    .when(!playing, |cell| cell.child((index + 1).to_string())),
            )
        })
        .when(columns.cover, |row| {
            row.child(
                div()
                    .w(px(42.))
                    .flex_shrink_0()
                    .child(super::cover::cover(cover.as_ref(), 30., 4., p)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().truncate().text_color(text).child(title))
                .when(track.favorite, |cell| {
                    cell.child(icons::icon(IconName::Heart, 13., accent))
                }),
        )
        .when(columns.artist, |row| {
            row.child(
                div()
                    .w(px(160.))
                    .flex_shrink_0()
                    .px(px(10.))
                    .truncate()
                    .text_color(muted)
                    .child(artist),
            )
        })
        .when(columns.album, |row| {
            row.child(
                div()
                    .w(px(180.))
                    .flex_shrink_0()
                    .px(px(10.))
                    .truncate()
                    .text_color(muted)
                    .child(album),
            )
        })
        .when(columns.genre, |row| {
            row.child(
                div()
                    .w(px(110.))
                    .flex_shrink_0()
                    .px(px(10.))
                    .truncate()
                    .text_color(muted)
                    .child(genre),
            )
        })
        .when(columns.year, |row| {
            row.child(
                div()
                    .w(px(60.))
                    .flex_shrink_0()
                    .px(px(10.))
                    .text_color(muted)
                    .child(year),
            )
        })
        .child(
            div()
                .w(px(64.))
                .flex_shrink_0()
                .text_align(gpui_kit::TextAlign::Right)
                .text_color(muted)
                .child(duration),
        )
        .child(
            div()
                .w(px(36.))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child({
                    let more_on_button = on_menu.clone();
                    div()
                        .id(more_id)
                        .size(px(28.))
                        .rounded(px(6.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.)
                        .group_hover(row_group, |button| button.opacity(1.))
                        .hover(move |button| button.bg(hover))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                            more_on_button(more_track.clone(), event.position, window, cx);
                            cx.stop_propagation();
                        })
                        .child(icons::icon(IconName::EllipsisVertical, 15., muted))
                }),
        )
}
