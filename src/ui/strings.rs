use crate::i18n::{is_simplified_chinese, tr};

pub fn not_playing() -> &'static str {
    tr("Not Playing", "未播放")
}

pub fn choose_a_track() -> &'static str {
    tr("Choose a track from your library", "从曲库中选择一首歌曲")
}

pub fn untitled() -> &'static str {
    tr("Untitled", "未命名")
}

pub fn unknown_artist() -> &'static str {
    tr("Unknown Artist", "未知艺术家")
}

pub fn unknown_track() -> &'static str {
    tr("Unknown Track", "未知曲目")
}

pub fn search_music() -> &'static str {
    tr("Search music", "搜索音乐")
}

pub fn back() -> &'static str {
    tr("Back", "返回")
}

pub fn find_in_songs() -> &'static str {
    tr("Find in Songs", "在歌曲中查找")
}

pub fn find_in_playlist() -> &'static str {
    tr("Find in Playlist", "在播放列表中查找")
}

pub fn songs() -> &'static str {
    tr("Songs", "歌曲")
}

pub fn songs_empty() -> &'static str {
    tr("No songs in your library yet", "曲库中还没有歌曲")
}

pub fn home() -> &'static str {
    tr("Home", "首页")
}

pub fn recently_added() -> &'static str {
    tr("Recently Added", "最近添加")
}

pub fn artists() -> &'static str {
    tr("Artists", "艺术家")
}

pub fn albums() -> &'static str {
    tr("Albums", "专辑")
}

pub fn artist() -> &'static str {
    tr("Artist", "艺术家")
}

pub fn album() -> &'static str {
    tr("Album", "专辑")
}

pub fn loading_artists() -> &'static str {
    tr("Loading artists…", "正在加载艺术家…")
}

pub fn loading_albums() -> &'static str {
    tr("Loading albums…", "正在加载专辑…")
}

pub fn loading_artist() -> &'static str {
    tr("Loading artist…", "正在加载艺术家…")
}

pub fn loading_album() -> &'static str {
    tr("Loading album…", "正在加载专辑…")
}

pub fn artists_empty() -> &'static str {
    tr("No artists in your library yet", "曲库中还没有艺术家")
}

pub fn albums_empty() -> &'static str {
    tr("No albums in your library yet", "曲库中还没有专辑")
}

pub fn all_playlists() -> &'static str {
    tr("All Playlists", "全部播放列表")
}

pub fn like() -> &'static str {
    tr("Like", "喜欢")
}

pub fn liked_description() -> &'static str {
    tr("Songs you've liked", "你喜欢的歌曲")
}

pub fn loading_liked() -> &'static str {
    tr("Loading liked songs…", "正在加载喜欢的歌曲…")
}

pub fn liked_empty() -> &'static str {
    tr("No liked songs yet", "还没有喜欢的歌曲")
}

pub fn playlist() -> &'static str {
    tr("Playlist", "播放列表")
}

pub fn playlists() -> &'static str {
    tr("Playlists", "播放列表")
}

pub fn search() -> &'static str {
    tr("Search", "搜索")
}

pub fn sign_in() -> &'static str {
    tr("Sign In", "登录")
}

pub fn signing_in() -> &'static str {
    tr("Signing in…", "正在登录…")
}

pub fn sign_in_subtitle() -> &'static str {
    tr(
        "Sign in to your private music library",
        "登录你的私人音乐库",
    )
}

pub fn username() -> &'static str {
    tr("Username", "用户名")
}

pub fn password() -> &'static str {
    tr("Password", "密码")
}

pub fn loading_songs() -> &'static str {
    tr("Loading songs…", "正在加载歌曲…")
}

pub fn loading_playlist() -> &'static str {
    tr("Loading playlist…", "正在加载播放列表…")
}

pub fn loading_playlists() -> &'static str {
    tr("Loading playlists…", "正在加载播放列表…")
}

pub fn loading() -> &'static str {
    tr("Loading…", "正在加载…")
}

pub fn unable_to_start_playback() -> &'static str {
    tr("Unable to start playback", "无法开始播放")
}

pub fn welcome_back() -> &'static str {
    tr("Welcome back", "欢迎回来")
}

pub fn your_library() -> &'static str {
    tr("Your private library", "你的私人音乐库")
}

pub fn playing_next() -> &'static str {
    tr("Playing Next", "接下来播放")
}

pub fn playing_from() -> &'static str {
    tr("Playing from", "播放来源")
}

pub fn now_playing() -> &'static str {
    tr("Now Playing", "正在播放")
}

pub fn clear() -> &'static str {
    tr("Clear", "清空")
}

pub fn queue_empty() -> &'static str {
    tr("Your queue is empty", "播放队列为空")
}

pub fn play_next() -> &'static str {
    tr("Play Next", "下一首播放")
}

pub fn move_to_end() -> &'static str {
    tr("Move to End", "移到队列末尾")
}

pub fn remove_from_queue() -> &'static str {
    tr("Remove", "移除")
}

pub fn add_to_queue() -> &'static str {
    tr("Add to Queue", "添加到队列")
}

pub fn listen_now() -> &'static str {
    tr("Listen Now", "立即收听")
}

pub fn see_all() -> &'static str {
    tr("See All", "查看全部")
}

pub fn home_empty_title() -> &'static str {
    tr("Your library is waiting", "曲库正等待你的音乐")
}

pub fn home_empty_body() -> &'static str {
    tr(
        "Upload music to start listening. New songs will show up here.",
        "导入音乐即可开始收听，新歌曲会显示在这里。",
    )
}

pub fn add_music() -> &'static str {
    tr("Add Music", "添加音乐")
}

pub fn choose_music_or_lyrics_files() -> &'static str {
    tr("Choose Music or LRC Files", "选择音乐或 LRC 文件")
}

pub fn songs_in_library(count: i64) -> String {
    if crate::i18n::is_simplified_chinese() {
        format!("曲库中有 {count} 首歌曲")
    } else if count == 1 {
        "1 song in your library".to_owned()
    } else {
        format!("{count} songs in your library")
    }
}

// Navigation and common actions ------------------------------------------------

pub fn online() -> &'static str {
    tr("Online", "在线")
}

pub fn discover() -> &'static str {
    tr("Discover", "发现")
}

pub fn saved_playlists() -> &'static str {
    tr("Saved Playlists", "收藏的播放列表")
}

pub fn liked_on_netease() -> &'static str {
    tr("Liked on NetEase", "网易云喜欢的音乐")
}

pub fn library() -> &'static str {
    tr("Library", "曲库")
}

pub fn play() -> &'static str {
    tr("Play", "播放")
}

pub fn shuffle() -> &'static str {
    tr("Shuffle", "随机播放")
}

pub fn pause() -> &'static str {
    tr("Pause", "暂停")
}

pub fn playback_mode() -> &'static str {
    tr("Playback Mode", "播放模式")
}

pub fn play_in_order() -> &'static str {
    tr("Play in Order", "顺序播放")
}

pub fn repeat_all() -> &'static str {
    tr("Repeat All", "列表循环")
}

pub fn repeat_one() -> &'static str {
    tr("Repeat One", "单曲循环")
}

pub fn collect() -> &'static str {
    tr("Collect", "收藏")
}

pub fn collected() -> &'static str {
    tr("Collected", "已收藏")
}

pub fn cancel() -> &'static str {
    tr("Cancel", "取消")
}

pub fn save() -> &'static str {
    tr("Save", "保存")
}

pub fn create() -> &'static str {
    tr("Create", "创建")
}

pub fn delete() -> &'static str {
    tr("Delete", "删除")
}

pub fn edit() -> &'static str {
    tr("Edit", "编辑")
}

pub fn done() -> &'static str {
    tr("Done", "完成")
}

pub fn close() -> &'static str {
    tr("Close", "关闭")
}

pub fn load_more() -> &'static str {
    tr("Load More", "加载更多")
}

pub fn time() -> &'static str {
    tr("Time", "时长")
}

pub fn duration() -> &'static str {
    tr("Duration", "时长")
}

pub fn year() -> &'static str {
    tr("Year", "年份")
}

pub fn format() -> &'static str {
    tr("Format", "格式")
}

pub fn genre() -> &'static str {
    tr("Genre", "流派")
}

pub fn album_artist() -> &'static str {
    tr("Album Artist", "专辑艺术家")
}

pub fn artwork() -> &'static str {
    tr("Artwork", "封面")
}

pub fn lyrics() -> &'static str {
    tr("Lyrics", "歌词")
}

pub fn file() -> &'static str {
    tr("File", "文件")
}

pub fn details() -> &'static str {
    tr("Details", "详情")
}

pub fn remove() -> &'static str {
    tr("Remove", "移除")
}

pub fn export() -> &'static str {
    tr("Export", "导出")
}

// Settings --------------------------------------------------------------------

pub fn settings() -> &'static str {
    tr("Settings", "设置")
}

pub fn settings_subtitle() -> &'static str {
    tr(
        "Language, online music, and app information.",
        "语言、在线音乐与应用信息。",
    )
}

pub fn general() -> &'static str {
    tr("General", "通用")
}

pub fn interface_language() -> &'static str {
    tr("Interface language", "界面语言")
}

pub fn interface_language_description() -> &'static str {
    tr(
        "Follow the system locale, or pin the UI language.",
        "跟随系统语言，或固定界面语言。",
    )
}

pub fn language_auto() -> &'static str {
    tr("Automatic", "自动")
}

pub fn online_music_section() -> &'static str {
    tr("Online Music", "在线音乐")
}

pub fn hide_vip_songs() -> &'static str {
    tr("Hide VIP songs without access", "隐藏无权限的 VIP 歌曲")
}

pub fn hide_vip_songs_description() -> &'static str {
    tr(
        "Remove membership-only NetEase tracks from playlists, liked songs, and search when the current account cannot play them in full.",
        "当前账号无法完整播放时，从歌单、喜欢的音乐和搜索结果中移除仅会员可听的网易云歌曲。",
    )
}

pub fn hidden_vip_songs(count: usize) -> String {
    if is_simplified_chinese() {
        format!("已隐藏 {count} 首当前账号无权限播放的 VIP 歌曲")
    } else if count == 1 {
        "1 VIP song is hidden because the current account cannot play it".to_owned()
    } else {
        format!("{count} VIP songs are hidden because the current account cannot play them")
    }
}

pub fn all_songs_hidden_vip() -> &'static str {
    tr(
        "All songs here are VIP-only and are hidden by Settings.",
        "这里的歌曲均为 VIP 歌曲，已按设置隐藏。",
    )
}

pub fn netease_account() -> &'static str {
    tr("NetEase account", "网易云账号")
}

pub fn account_not_signed_in() -> &'static str {
    tr("Not signed in", "未登录")
}

pub fn vip_account() -> &'static str {
    tr("Membership active", "会员有效")
}

pub fn regular_account() -> &'static str {
    tr("Regular account", "普通账号")
}

pub fn about() -> &'static str {
    tr("About", "关于")
}

pub fn about_description() -> &'static str {
    tr(
        "An Apple Music-inspired local player with NetEase Cloud Music.",
        "受 Apple Music 启发的本地播放器，支持网易云音乐。",
    )
}

pub fn version() -> &'static str {
    tr("Version", "版本")
}

// Online music ----------------------------------------------------------------

pub fn online_music() -> &'static str {
    tr("Recommended Playlists", "推荐歌单")
}

pub fn online_subtitle() -> &'static str {
    tr(
        "NetEase personalized picks and the playlist square",
        "网易云的个性化推荐与分类广场",
    )
}

pub fn personalized() -> &'static str {
    tr("Personalized", "个性化推荐")
}

pub fn all_playlists_square() -> &'static str {
    tr("All Playlists", "全部歌单")
}

pub fn recommended_for_you() -> &'static str {
    tr("Recommended for You", "为你推荐")
}

pub fn charts() -> &'static str {
    tr("Charts", "榜单")
}

pub fn loading_online() -> &'static str {
    tr("Loading online music…", "正在加载在线音乐…")
}

pub fn no_online_music() -> &'static str {
    tr(
        "No online music is available right now",
        "暂时没有可用的在线音乐",
    )
}

pub fn saved_playlists_subtitle() -> &'static str {
    tr(
        "Playlists you collected on NetEase Cloud Music",
        "你在网易云音乐收藏的播放列表",
    )
}

pub fn sign_in_saved_playlists() -> &'static str {
    tr(
        "Sign in from the sidebar to see the playlists you collected",
        "请从侧边栏登录以查看收藏的播放列表",
    )
}

pub fn loading_saved_playlists() -> &'static str {
    tr("Loading saved playlists…", "正在加载收藏的播放列表…")
}

pub fn no_saved_playlists() -> &'static str {
    tr(
        "You have not collected any playlists yet",
        "你还没有收藏任何播放列表",
    )
}

pub fn liked_online_subtitle() -> &'static str {
    tr(
        "Songs you liked on NetEase Cloud Music",
        "你在网易云音乐喜欢的歌曲",
    )
}

pub fn sign_in_liked_online() -> &'static str {
    tr(
        "Sign in from the sidebar to see the songs you liked on NetEase",
        "请从侧边栏登录以查看在网易云音乐喜欢的歌曲",
    )
}

pub fn loading_liked_online() -> &'static str {
    tr("Loading liked songs…", "正在加载喜欢的歌曲…")
}

pub fn no_liked_online() -> &'static str {
    tr(
        "You have not liked any songs on NetEase yet",
        "你还没有在网易云音乐喜欢任何歌曲",
    )
}

pub fn playlist_no_songs() -> &'static str {
    tr(
        "This playlist has no playable songs",
        "此播放列表没有可播放的歌曲",
    )
}

pub fn songs_count(count: u64) -> String {
    if crate::i18n::is_simplified_chinese() {
        format!("{count} 首歌曲")
    } else if count == 1 {
        "1 song".to_owned()
    } else {
        format!("{count} songs")
    }
}

// Player and menus ------------------------------------------------------------

pub fn get_info() -> &'static str {
    tr("Get Info", "查看信息")
}

pub fn copy() -> &'static str {
    tr("Copy", "复制")
}

pub fn song_info_copied() -> &'static str {
    tr("Song info copied", "歌曲信息已复制")
}

pub fn go_to_artist() -> &'static str {
    tr("Go to Artist", "前往艺术家")
}

pub fn go_to_album() -> &'static str {
    tr("Go to Album", "前往专辑")
}

pub fn playback_position() -> &'static str {
    tr("Playback position", "播放位置")
}

pub fn unlike() -> &'static str {
    tr("Unlike", "取消喜欢")
}

pub fn trial() -> &'static str {
    tr("Trial", "试听")
}

pub fn trial_notice() -> &'static str {
    tr(
        "NetEase only provides a 30-second preview of this track for the current account.",
        "网易云当前账号对该歌曲仅提供 30 秒试听。",
    )
}

pub fn buffering() -> &'static str {
    tr("Buffering…", "正在缓冲…")
}
