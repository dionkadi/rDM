//! MPEG-DASH (`.mpd`) manifest parsing.
//!
//! Like HLS, a `.mpd` URL is a table of contents, not media. A DASH VOD
//! manifest names one *representation* per track (video and audio are
//! usually separate) and describes each representation's initialization
//! section and media segments. This module is the pure reading half:
//! `task.rs` fetches and assembles the pieces.
//!
//! Scope:
//!
//! * `SegmentTemplate` (with `$Number$` / `$Time$` / `$RepresentationID$` /
//!   `$Bandwidth$`, and `SegmentTimeline`), `SegmentList` (including
//!   `mediaRange`), and `SegmentBase` (a single file) are understood.
//! * `BaseURL` is followed at the MPD, Period, AdaptationSet and
//!   Representation levels and relative URLs resolve against it.
//! * `ContentProtection` means the stream is DRM/encrypted. DASH has no
//!   clear-key AES-128 scheme equivalent to HLS's, so a protected
//!   manifest is refused with the protection scheme in the message
//!   instead of downloading ciphertext as media.
//! * Multiple Periods are common only for ad insertion; the first
//!   Period that yields a usable video or audio representation wins.
//!   Concatenating several periods into one file is a different problem
//!   (timeline resets + per-period init sections), so it is not guessed
//!   at here.

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use quick_xml::XmlVersion;
use url::Url;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DashError {
    #[error("not a DASH manifest (missing <MPD>)")]
    NotManifest,
    #[error("could not parse the manifest: {0}")]
    Parse(String),
    #[error(
        "this DASH stream is DRM-protected ({0}); DM only downloads unencrypted DASH streams"
    )]
    Protected(String),
    #[error("the manifest lists no downloadable video or audio representation")]
    Empty,
}

/// A media segment (or initialization section) of a representation.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    /// Absolute URI, resolved against the effective `BaseURL`.
    pub uri: String,
    /// `(length, offset)` byte range within `uri`, when the manifest gives
    /// one (`SegmentList/SegmentURL@mediaRange`, `Initialization@range`).
    pub range: Option<(u64, u64)>,
    /// Duration in seconds (0.0 when the manifest does not state one).
    pub duration: f64,
}

/// One downloadable representation.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub kind: TrackKind,
    pub id: String,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub mime_type: Option<String>,
    pub codecs: Option<String>,
    /// Initialization section (`<SegmentTemplate initialization>` or
    /// `<Initialization>`), written once before the segments.
    pub init: Option<Segment>,
    pub segments: Vec<Segment>,
    /// Sum of the segment durations (0.0 when unknown).
    pub duration: f64,
}

impl Track {
    /// Container extension implied by the MIME type; `mp4` otherwise.
    pub fn extension(&self) -> &'static str {
        match self.mime_type.as_deref() {
            Some(m) if m.contains("webm") => "webm",
            _ => "mp4",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackKind {
    Video,
    Audio,
}

impl TrackKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
        }
    }
}

/// A parsed manifest: the tracks of the chosen Period plus the total
/// presentation duration when the manifest states it.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub duration: Option<f64>,
    pub tracks: Vec<Track>,
}

/// The representations to download. `audio` is `None` when the selected
/// video representation already carries audio, or when the manifest
/// only has one kind of track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Selection<'a> {
    pub video: Option<&'a Track>,
    pub audio: Option<&'a Track>,
}

impl Manifest {
    /// Highest resolution video (bandwidth breaks ties) and highest
    /// bandwidth audio. A representation that holds both (muxed) is
    /// selected as video; with no separate audio track it is the whole
    /// file.
    pub fn select(&self) -> Selection<'_> {
        let video = self
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Video)
            .max_by_key(|t| (t.height.unwrap_or(0), t.bandwidth));
        let audio = self
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Audio)
            .max_by_key(|t| t.bandwidth);
        Selection { video, audio }
    }
}

/// Is this URL a DASH manifest?
pub fn is_dash_url(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.to_ascii_lowercase().ends_with(".mpd")
}

// ── tiny XML tree ────────────────────────────────────────────────

#[derive(Debug, Default)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    text: String,
}

impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|n| n.name == name)
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |n| n.name == name)
    }

    fn find(&self, name: &str) -> Option<&Node> {
        if self.name == name {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.find(name))
    }
}

fn local_name(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    s.rsplit(':').next().unwrap_or(&s).to_string()
}

fn make_node(e: &quick_xml::events::BytesStart<'_>) -> Result<Node, DashError> {
    let mut attrs = Vec::new();
    for attr in e.attributes().with_checks(false) {
        let attr = attr.map_err(|err| DashError::Parse(err.to_string()))?;
        let key = local_name(attr.key.as_ref());
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|err| DashError::Parse(err.to_string()))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Node {
        name: local_name(e.name().as_ref()),
        attrs,
        children: Vec::new(),
        text: String::new(),
    })
}

fn parse_tree(xml: &str) -> Result<Node, DashError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);
    let mut stack: Vec<Node> = Vec::new();
    let mut root: Option<Node> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => stack.push(make_node(&e)?),
            Ok(Event::Empty(e)) => {
                let node = make_node(&e)?;
                attach(&mut stack, &mut root, node)?;
            }
            Ok(Event::End(_)) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| DashError::Parse("unbalanced closing tag".into()))?;
                attach(&mut stack, &mut root, node)?;
            }
            Ok(Event::Text(t)) => {
                if let Some(current) = stack.last_mut() {
                    let text = t
                        .decode()
                        .map_err(|err| DashError::Parse(err.to_string()))?;
                    current.text.push_str(&text);
                }
            }
            Ok(Event::CData(c)) => {
                if let Some(current) = stack.last_mut() {
                    let text = c
                        .decode()
                        .map_err(|err| DashError::Parse(err.to_string()))?;
                    current.text.push_str(&text);
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(err) => return Err(DashError::Parse(err.to_string())),
        }
    }
    if !stack.is_empty() {
        return Err(DashError::Parse("unclosed element".into()));
    }
    root.ok_or(DashError::NotManifest)
}

fn attach(stack: &mut [Node], root: &mut Option<Node>, node: Node) -> Result<(), DashError> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else if root.is_none() {
        *root = Some(node);
    } else {
        return Err(DashError::Parse("more than one root element".into()));
    }
    Ok(())
}

// ── attribute helpers ────────────────────────────────────────────

fn attr_u64(node: &Node, name: &str) -> Option<u64> {
    node.attr(name).and_then(|v| v.trim().parse().ok())
}

fn attr_u32(node: &Node, name: &str) -> Option<u32> {
    attr_u64(node, name).and_then(|v| u32::try_from(v).ok())
}

fn attr_f64(node: &Node, name: &str) -> Option<f64> {
    node.attr(name).and_then(|v| v.trim().parse().ok())
}

/// Parse an ISO 8601 duration (`PT1H2M3.5S`, also `P1DT2H`).
pub fn parse_iso_duration(input: &str) -> Option<f64> {
    let s = input.trim().strip_prefix('P')?;
    if s.is_empty() {
        return None;
    }
    let mut total = 0.0f64;
    let mut in_time = false;
    let mut num = String::new();
    for ch in s.chars() {
        match ch {
            'T' => {
                in_time = true;
                if !num.is_empty() {
                    return None;
                }
            }
            'Y' => total += num.parse::<f64>().ok()? * 365.0 * 86_400.0,
            'M' if in_time => total += num.parse::<f64>().ok()? * 60.0,
            'M' => total += num.parse::<f64>().ok()? * 30.0 * 86_400.0,
            'W' => total += num.parse::<f64>().ok()? * 7.0 * 86_400.0,
            'D' => total += num.parse::<f64>().ok()? * 86_400.0,
            'H' => total += num.parse::<f64>().ok()? * 3_600.0,
            'S' => total += num.parse::<f64>().ok()?,
            c if c.is_ascii_digit() || c == '.' => {
                num.push(c);
                continue;
            }
            _ => return None,
        }
        num.clear();
    }
    Some(total)
}

/// `SegmentURL@mediaRange="123-456"` → `(length, offset)`.
fn parse_byte_range(raw: &str) -> Option<(u64, u64)> {
    let (start, end) = raw.trim().split_once('-')?;
    let start: u64 = start.trim().parse().ok()?;
    let end: u64 = end.trim().parse().ok()?;
    if end < start {
        return None;
    }
    Some((end - start + 1, start))
}

fn format_number(value: u64, format: Option<&str>) -> String {
    let Some(fmt) = format else {
        return value.to_string();
    };
    // DASH formats look like `05d` / `5d` (printf-style width, optional
    // zero padding). Anything else falls back to the plain number.
    let Some(width) = fmt.strip_suffix('d') else {
        return value.to_string();
    };
    let zero_pad = width.starts_with('0');
    let width: usize = width.trim_start_matches('0').parse().unwrap_or(0);
    if width == 0 {
        value.to_string()
    } else if zero_pad {
        format!("{value:0width$}")
    } else {
        format!("{value:width$}")
    }
}

/// Fill a `SegmentTemplate` identifier string. Unknown `$…$` tokens are
/// left verbatim, which is what the spec prescribes for unrecognised
/// identifiers.
fn substitute(
    template: &str,
    rep_id: &str,
    bandwidth: u64,
    number: u64,
    time: u64,
) -> String {
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(stripped) = after.strip_prefix('$') {
            out.push('$');
            rest = stripped;
            continue;
        }
        let Some(end) = after.find('$') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let token = &after[..end];
        let (name, format) = match token.split_once('%') {
            Some((name, format)) => (name, Some(format)),
            None => (token, None),
        };
        match name {
            "RepresentationID" => out.push_str(rep_id),
            "Number" => out.push_str(&format_number(number, format)),
            "Time" => out.push_str(&format_number(time, format)),
            "Bandwidth" => out.push_str(&format_number(bandwidth, format)),
            _ => {
                out.push('$');
                out.push_str(token);
                out.push('$');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn resolve_uri(base: &Url, raw: &str) -> Result<String, DashError> {
    base.join(raw.trim())
        .map(|u| u.to_string())
        .map_err(|e| DashError::Parse(format!("bad segment URI {raw:?}: {e}")))
}

/// Follow a `BaseURL` child, if present, against the inherited base.
fn effective_base(current: &Url, node: &Node) -> Result<Url, DashError> {
    match node.child("BaseURL") {
        Some(base_node) if !base_node.text.trim().is_empty() => current
            .join(base_node.text.trim())
            .map_err(|e| DashError::Parse(format!("bad BaseURL {:?}: {e}", base_node.text))),
        _ => Ok(current.clone()),
    }
}

// ── segment information ──────────────────────────────────────────

#[derive(Default)]
struct TemplateInfo {
    media: Option<String>,
    initialization: Option<String>,
    timescale: f64,
    duration: Option<u64>,
    start_number: u64,
    timeline: Vec<TimeEntry>,
}

struct TimeEntry {
    time: Option<u64>,
    duration: u64,
    repeat: i64,
}

fn parse_timeline(node: &Node) -> Vec<TimeEntry> {
    node.children_named("S")
        .filter_map(|s| {
            let duration = attr_u64(s, "d")?;
            if duration == 0 {
                return None;
            }
            Some(TimeEntry {
                time: attr_u64(s, "t"),
                duration,
                repeat: s
                    .attr("r")
                    .and_then(|v| v.trim().parse::<i64>().ok())
                    .unwrap_or(0),
            })
        })
        .collect()
}

/// Maximum segments generated for one representation. A manifest that
/// asks for more than this is malformed (or hostile), not a movie.
const MAX_SEGMENTS: usize = 200_000;

fn template_from_nodes(
    parents: &[&Node],
) -> Result<Option<(TemplateInfo, String)>, DashError> {
    let templates: Vec<&Node> = parents
        .iter()
        .filter_map(|p| p.child("SegmentTemplate"))
        .collect();
    if templates.is_empty() {
        return Ok(None);
    }

    // Attributes merge from the outer scope inward: a Representation's
    // SegmentTemplate often only overrides `startNumber`.
    let mut info = TemplateInfo {
        timescale: 1.0,
        start_number: 1,
        ..Default::default()
    };
    for node in &templates {
        if let Some(v) = node.attr("media") {
            info.media = Some(v.to_string());
        }
        if let Some(v) = node.attr("initialization") {
            info.initialization = Some(v.to_string());
        }
        if let Some(v) = attr_f64(node, "timescale").filter(|v| *v > 0.0) {
            info.timescale = v;
        }
        if let Some(v) = attr_u64(node, "duration") {
            info.duration = Some(v);
        }
        if let Some(v) = attr_u64(node, "startNumber") {
            info.start_number = v;
        }
    }
    info.timeline = templates
        .iter()
        .rev()
        .find_map(|t| t.child("SegmentTimeline"))
        .map(parse_timeline)
        .unwrap_or_default();

    let Some(media) = info.media.clone() else {
        return Ok(None);
    };
    Ok(Some((info, media)))
}

fn build_segments(
    base: &Url,
    rep_id: &str,
    bandwidth: u64,
    info: &TemplateInfo,
    media: &str,
    period_duration: Option<f64>,
) -> Result<(Option<Segment>, Vec<Segment>), DashError> {
    let mut init = None;
    if let Some(init_template) = &info.initialization {
        init = Some(Segment {
            uri: resolve_uri(
                base,
                &substitute(init_template, rep_id, bandwidth, info.start_number, 0),
            )?,
            range: None,
            duration: 0.0,
        });
    }

    let mut segments = Vec::new();
    if !info.timeline.is_empty() {
        let mut time: u64 = 0;
        let mut number = info.start_number;
        for entry in &info.timeline {
            if let Some(t) = entry.time {
                time = t;
            }
            let mut repeats = entry.repeat.max(0) as u64 + 1;
            if entry.repeat < 0 {
                // `r="-1"` means "repeat until the period ends".
                let end = period_duration
                    .map(|d| (d * info.timescale).floor() as u64)
                    .ok_or_else(|| {
                        DashError::Parse(
                            "SegmentTimeline uses r=-1 but the manifest gives no period duration"
                                .into(),
                        )
                    })?;
                repeats = end.saturating_sub(time) / entry.duration.max(1);
                repeats = repeats.max(1);
            }
            for _ in 0..repeats {
                if segments.len() >= MAX_SEGMENTS {
                    return Err(DashError::Parse(
                        "the manifest asks for an implausible number of segments".into(),
                    ));
                }
                segments.push(Segment {
                    uri: resolve_uri(
                        base,
                        &substitute(media, rep_id, bandwidth, number, time),
                    )?,
                    range: None,
                    duration: entry.duration as f64 / info.timescale,
                });
                time = time.saturating_add(entry.duration);
                number = number.saturating_add(1);
            }
        }
        return Ok((init, segments));
    }

    let Some(seg_duration) = info.duration.filter(|d| *d > 0) else {
        return Err(DashError::Parse(
            "SegmentTemplate has neither SegmentTimeline nor a duration".into(),
        ));
    };
    let Some(period_duration) = period_duration else {
        return Err(DashError::Parse(
            "SegmentTemplate needs the Period/mediaPresentationDuration to know \
             how many segments there are"
                .into(),
        ));
    };
    let count = ((period_duration * info.timescale) / seg_duration as f64).ceil() as u64;
    if count > MAX_SEGMENTS as u64 {
        return Err(DashError::Parse(
            "the manifest asks for an implausible number of segments".into(),
        ));
    }
    for i in 0..count {
        segments.push(Segment {
            uri: resolve_uri(
                base,
                &substitute(
                    media,
                    rep_id,
                    bandwidth,
                    info.start_number.saturating_add(i),
                    i.saturating_mul(seg_duration),
                ),
            )?,
            range: None,
            duration: seg_duration as f64 / info.timescale,
        });
    }
    Ok((init, segments))
}

fn list_from_node(
    base: &Url,
    node: &Node,
    period_duration: Option<f64>,
) -> Result<Option<(Option<Segment>, Vec<Segment>)>, DashError> {
    let Some(list) = node.child("SegmentList") else {
        return Ok(None);
    };
    let timescale = attr_f64(list, "timescale")
        .filter(|v| *v > 0.0)
        .unwrap_or(1.0);
    let mut segment_duration = attr_u64(list, "duration")
        .map(|d| d as f64 / timescale)
        .unwrap_or(0.0);

    // A SegmentList may carry a SegmentTimeline whose durations override
    // the `duration` attribute.
    let timeline = list
        .child("SegmentTimeline")
        .map(parse_timeline)
        .unwrap_or_default();
    let mut timeline_durations: Vec<f64> = Vec::new();
    if !timeline.is_empty() {
        let mut time: u64 = 0;
        for entry in &timeline {
            if let Some(t) = entry.time {
                time = t;
            }
            let mut repeats = entry.repeat.max(0) as u64 + 1;
            if entry.repeat < 0 {
                let end = period_duration
                    .map(|d| (d * timescale).floor() as u64)
                    .ok_or_else(|| {
                        DashError::Parse(
                            "SegmentTimeline uses r=-1 but the manifest gives no period duration"
                                .into(),
                        )
                    })?;
                repeats = end.saturating_sub(time) / entry.duration.max(1);
                repeats = repeats.max(1);
            }
            for _ in 0..repeats {
                timeline_durations.push(entry.duration as f64 / timescale);
                time = time.saturating_add(entry.duration);
            }
        }
    }

    let init = list.child("Initialization").map(|n| {
        let uri = match n.attr("sourceURL") {
            Some(u) => resolve_uri(base, u)?,
            None => base.to_string(),
        };
        Ok::<Segment, DashError>(Segment {
            uri,
            range: n.attr("range").and_then(parse_byte_range),
            duration: 0.0,
        })
    });
    let init = match init {
        Some(Ok(s)) => Some(s),
        Some(Err(e)) => return Err(e),
        None => None,
    };

    let mut segments = Vec::new();
    for (index, seg) in list.children_named("SegmentURL").enumerate() {
        let uri = match seg.attr("media") {
            Some(u) => resolve_uri(base, u)?,
            None => base.to_string(),
        };
        let duration = timeline_durations
            .get(index)
            .copied()
            .unwrap_or(segment_duration);
        if duration > 0.0 {
            segment_duration = duration;
        }
        segments.push(Segment {
            uri,
            range: seg.attr("mediaRange").and_then(parse_byte_range),
            duration,
        });
    }
    if segments.is_empty() {
        return Ok(None);
    }
    Ok(Some((init, segments)))
}

fn base_from_node(
    base: &Url,
    node: &Node,
    index_range: Option<&str>,
) -> Result<Option<(Option<Segment>, Vec<Segment>)>, DashError> {
    let Some(base_node) = node.child("SegmentBase") else {
        return Ok(None);
    };
    let init = base_node.child("Initialization").map(|n| {
        let uri = match n.attr("sourceURL") {
            Some(u) => resolve_uri(base, u)?,
            None => base.to_string(),
        };
        Ok::<Segment, DashError>(Segment {
            uri,
            range: n
                .attr("range")
                .and_then(parse_byte_range)
                .or_else(|| index_range.and_then(parse_byte_range)),
            duration: 0.0,
        })
    });
    let init = match init {
        Some(Ok(s)) => Some(s),
        Some(Err(e)) => return Err(e),
        None => None,
    };
    // SegmentBase means the representation is one media file at the
    // effective BaseURL. The index range is just where its index lives;
    // downloading the whole file gives a complete, playable result.
    Ok(Some((
        init,
        vec![Segment {
            uri: base.to_string(),
            range: None,
            duration: 0.0,
        }],
    )))
}

// ── the manifest ─────────────────────────────────────────────────

fn track_kind(
    adaptation: &Node,
    representation: &Node,
) -> Option<TrackKind> {
    let attr = |name: &str| {
        representation
            .attr(name)
            .or_else(|| adaptation.attr(name))
            .map(|v| v.to_ascii_lowercase())
    };
    if let Some(ct) = attr("contentType") {
        if ct.contains("video") {
            return Some(TrackKind::Video);
        }
        if ct.contains("audio") {
            return Some(TrackKind::Audio);
        }
        if ct.contains("text") || ct.contains("image") {
            return None;
        }
    }
    if let Some(mime) = attr("mimeType") {
        if mime.starts_with("video/") {
            return Some(TrackKind::Video);
        }
        if mime.starts_with("audio/") {
            return Some(TrackKind::Audio);
        }
    }
    if representation.attr("width").is_some() || adaptation.attr("width").is_some() {
        return Some(TrackKind::Video);
    }
    if representation.attr("audioSamplingRate").is_some()
        || adaptation.attr("audioSamplingRate").is_some()
    {
        return Some(TrackKind::Audio);
    }
    None
}

fn parse_representation(
    adaptation: &Node,
    representation: &Node,
    base: &Url,
    period_duration: Option<f64>,
) -> Result<Option<Track>, DashError> {
    let Some(kind) = track_kind(adaptation, representation) else {
        return Ok(None);
    };
    let rep_base = effective_base(base, representation)?;
    let id = representation.attr("id").unwrap_or("0").to_string();
    let bandwidth = attr_u64(representation, "bandwidth").unwrap_or(0);

    let (init, segments) = if let Some(from_template) =
        template_from_nodes(&[adaptation, representation])?
    {
        let (info, media) = from_template;
        build_segments(
            &rep_base,
            &id,
            bandwidth,
            &info,
            &media,
            period_duration,
        )?
    } else if let Some(from_list) = list_from_node(&rep_base, representation, period_duration)?
        .or(list_from_node(&rep_base, adaptation, period_duration)?)
    {
        from_list
    } else if let Some(from_base) = base_from_node(&rep_base, representation, None)?
        .or(base_from_node(&rep_base, adaptation, None)?)
    {
        from_base
    } else {
        // A representation with just a BaseURL pointing at one file.
        let has_base = representation.child("BaseURL").is_some()
            || adaptation.child("BaseURL").is_some();
        if has_base {
            (None, vec![Segment {
                uri: rep_base.to_string(),
                range: None,
                duration: 0.0,
            }])
        } else {
            return Ok(None);
        }
    };

    if segments.is_empty() {
        return Ok(None);
    }
    let duration: f64 = segments.iter().map(|s| s.duration).sum();
    let duration = if duration > 0.0 {
        duration
    } else {
        period_duration.unwrap_or(0.0)
    };
    Ok(Some(Track {
        kind,
        id,
        bandwidth,
        width: attr_u32(representation, "width")
            .or_else(|| attr_u32(adaptation, "width")),
        height: attr_u32(representation, "height")
            .or_else(|| attr_u32(adaptation, "height")),
        mime_type: representation
            .attr("mimeType")
            .or_else(|| adaptation.attr("mimeType"))
            .map(|v| v.to_string()),
        codecs: representation
            .attr("codecs")
            .or_else(|| adaptation.attr("codecs"))
            .map(|v| v.to_string()),
        init,
        segments,
        duration,
    }))
}

fn protection_description(cp: &Node) -> String {
    let scheme = cp.attr("schemeIdUri").unwrap_or("unknown scheme");
    match cp.attr("value") {
        Some(value) if !value.trim().is_empty() => format!("{scheme}, {value}"),
        _ => scheme.to_string(),
    }
}

/// Parse a manifest against the URL it was fetched from.
pub fn parse(text: &str, base: &Url) -> Result<Manifest, DashError> {
    // Strip a UTF-8 BOM and leading whitespace/comments the XML reader
    // tolerates, so a `#EXTM3U`-like prefix sniff fails cleanly.
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with('<') {
        return Err(DashError::NotManifest);
    }
    let root = parse_tree(trimmed)?;
    if root.name != "MPD" {
        return Err(DashError::NotManifest);
    }
    if let Some(cp) = root.find("ContentProtection") {
        return Err(DashError::Protected(protection_description(cp)));
    }

    let duration = root
        .attr("mediaPresentationDuration")
        .and_then(parse_iso_duration);
    let mpd_base = effective_base(base, &root)?;

    let periods: Vec<&Node> = root.children_named("Period").collect();
    if periods.is_empty() {
        return Err(DashError::Empty);
    }

    for period in periods {
        let period_base = effective_base(&mpd_base, period)?;
        let period_duration = period
            .attr("duration")
            .and_then(parse_iso_duration)
            .or(duration);
        let mut tracks = Vec::new();
        for adaptation in period.children_named("AdaptationSet") {
            let adaptation_base = effective_base(&period_base, adaptation)?;
            for representation in adaptation.children_named("Representation") {
                if let Some(track) = parse_representation(
                    adaptation,
                    representation,
                    &adaptation_base,
                    period_duration,
                )? {
                    tracks.push(track);
                }
            }
        }
        if !tracks.is_empty() {
            return Ok(Manifest { duration, tracks });
        }
    }
    Err(DashError::Empty)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://cdn.test/dash/stream.mpd").unwrap()
    }

    fn sample_mpd(period_duration: &str, mpd_duration: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" type="static"
     mediaPresentationDuration="{mpd_duration}">
  <Period duration="{period_duration}">
    <AdaptationSet mimeType="video/mp4" contentType="video" codecs="avc1.64001f">
      <SegmentTemplate timescale="1000" duration="4000" startNumber="1"
                       initialization="video/init-$RepresentationID$.mp4"
                       media="video/$RepresentationID$-$Number$.m4s"/>
      <Representation id="720" bandwidth="2000000" width="1280" height="720"/>
      <Representation id="1080" bandwidth="5000000" width="1920" height="1080"/>
    </AdaptationSet>
    <AdaptationSet mimeType="audio/mp4" contentType="audio" codecs="mp4a.40.2">
      <SegmentTemplate timescale="1000" duration="4000" startNumber="1"
                       initialization="audio/init.mp4"
                       media="audio/seg-$Number$.m4s"/>
      <Representation id="audio" bandwidth="128000" audioSamplingRate="48000"/>
    </AdaptationSet>
  </Period>
</MPD>"#
        )
    }

    #[test]
    fn parses_templates_and_selects_the_best_tracks() {
        let manifest = parse(&sample_mpd("PT8S", "PT8S"), &base()).unwrap();
        assert_eq!(manifest.duration, Some(8.0));
        let selection = manifest.select();
        let video = selection.video.expect("video track");
        let audio = selection.audio.expect("audio track");
        assert_eq!(video.id, "1080");
        assert_eq!(video.height, Some(1080));
        assert_eq!(video.segments.len(), 2);
        assert_eq!(video.init.as_ref().unwrap().uri, "https://cdn.test/dash/video/init-1080.mp4");
        assert_eq!(
            video.segments[0].uri,
            "https://cdn.test/dash/video/1080-1.m4s"
        );
        assert_eq!(
            video.segments[1].uri,
            "https://cdn.test/dash/video/1080-2.m4s"
        );
        assert!((video.segments[0].duration - 4.0).abs() < 1e-9);
        assert_eq!(audio.id, "audio");
        assert_eq!(audio.segments[1].uri, "https://cdn.test/dash/audio/seg-2.m4s");
        assert_eq!(video.mime_type.as_deref(), Some("video/mp4"));
    }

    #[test]
    fn follows_baseurl_at_every_level() {
        let mpd = r#"<MPD mediaPresentationDuration="PT4S">
  <BaseURL>https://media.test/root/</BaseURL>
  <Period><BaseURL>period/</BaseURL>
    <AdaptationSet mimeType="video/mp4">
      <BaseURL>video/</BaseURL>
      <SegmentTemplate duration="2" timescale="1" media="$Number$.m4s"/>
      <Representation id="v" bandwidth="1000" height="100"><BaseURL>low/</BaseURL></Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let manifest = parse(mpd, &base()).unwrap();
        let video = manifest.select().video.unwrap();
        assert_eq!(video.segments[0].uri, "https://media.test/root/period/video/low/1.m4s");
    }

    #[test]
    fn parses_segment_timeline_with_time_and_repeats() {
        let mpd = r#"<MPD>
  <Period duration="PT6S">
    <AdaptationSet mimeType="video/mp4">
      <SegmentTemplate timescale="1000" startNumber="5"
                       initialization="init.mp4" media="seg-$Time$-$Number$.m4s">
        <SegmentTimeline>
          <S t="0" d="2000" r="2"/>
        </SegmentTimeline>
      </SegmentTemplate>
      <Representation id="v" bandwidth="1000"/>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let manifest = parse(mpd, &base()).unwrap();
        let track = &manifest.tracks[0];
        assert_eq!(track.segments.len(), 3);
        assert_eq!(track.segments[0].uri, "https://cdn.test/dash/seg-0-5.m4s");
        assert_eq!(track.segments[1].uri, "https://cdn.test/dash/seg-2000-6.m4s");
        assert_eq!(track.segments[2].uri, "https://cdn.test/dash/seg-4000-7.m4s");
        assert!((track.duration - 6.0).abs() < 1e-9);
    }

    #[test]
    fn segment_list_supports_media_ranges() {
        let mpd = r#"<MPD mediaPresentationDuration="PT4S">
  <Period>
    <AdaptationSet mimeType="video/mp4">
      <Representation id="v" bandwidth="1000">
        <BaseURL>one.mp4</BaseURL>
        <SegmentList timescale="1000" duration="2000">
          <Initialization range="0-99"/>
          <SegmentURL mediaRange="100-1099"/>
          <SegmentURL mediaRange="1100-2099"/>
        </SegmentList>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let manifest = parse(mpd, &base()).unwrap();
        let track = &manifest.tracks[0];
        assert_eq!(track.segments.len(), 2);
        assert_eq!(track.segments[0].range, Some((1000, 100)));
        assert_eq!(track.segments[1].range, Some((1000, 1100)));
        assert_eq!(track.segments[0].uri, "https://cdn.test/dash/one.mp4");
        assert_eq!(track.init.as_ref().unwrap().range, Some((100, 0)));
    }

    #[test]
    fn segment_base_is_one_file() {
        let mpd = r#"<MPD>
  <Period duration="PT4S">
    <AdaptationSet mimeType="audio/mp4" contentType="audio">
      <Representation id="a" bandwidth="128000">
        <BaseURL>audio.mp4</BaseURL>
        <SegmentBase indexRange="0-999"><Initialization range="0-99"/></SegmentBase>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let manifest = parse(mpd, &base()).unwrap();
        let track = &manifest.tracks[0];
        assert_eq!(track.kind, TrackKind::Audio);
        assert_eq!(track.segments.len(), 1);
        assert_eq!(track.segments[0].uri, "https://cdn.test/dash/audio.mp4");
        assert_eq!(track.init.as_ref().unwrap().range, Some((100, 0)));
        assert_eq!(track.duration, 4.0);
    }

    #[test]
    fn a_drm_manifest_is_refused_with_the_scheme() {
        let mpd = r#"<MPD>
  <Period>
    <AdaptationSet mimeType="video/mp4">
      <ContentProtection schemeIdUri="urn:mpeg:dash:mp4protection:2011" value="cenc"/>
      <Representation id="v" bandwidth="1000"/>
    </AdaptationSet>
  </Period>
</MPD>"#;
        let err = parse(mpd, &base()).unwrap_err();
        match err {
            DashError::Protected(desc) => {
                assert!(desc.contains("mp4protection"), "{desc}");
                assert!(desc.contains("cenc"), "{desc}");
            }
            other => panic!("expected Protected, got {other:?}"),
        }
    }

    #[test]
    fn rejects_a_non_mpd_document() {
        assert_eq!(
            parse("<html><body>404</body></html>", &base()).unwrap_err(),
            DashError::NotManifest
        );
        assert_eq!(
            parse("#EXTM3U\n#EXTINF:1,\na.ts\n", &base()).unwrap_err(),
            DashError::NotManifest
        );
    }

    #[test]
    fn rejects_a_manifest_without_tracks() {
        assert_eq!(
            parse("<MPD><Period/></MPD>", &base()).unwrap_err(),
            DashError::Empty
        );
    }

    #[test]
    fn parses_iso_durations() {
        assert!((parse_iso_duration("PT1H2M3.5S").unwrap() - 3723.5).abs() < 1e-9);
        assert!((parse_iso_duration("P1DT2H").unwrap() - 93600.0).abs() < 1e-9);
        assert!((parse_iso_duration("PT0S").unwrap()).abs() < 1e-9);
        assert_eq!(parse_iso_duration("1H"), None);
    }

    #[test]
    fn substitutes_template_tokens_and_formats() {
        assert_eq!(
            substitute("$RepresentationID$/$Number%05d$-$Time$-$Bandwidth$", "v1", 500, 7, 42),
            "v1/00007-42-500"
        );
        assert_eq!(substitute("a$$b", "v", 1, 1, 1), "a$b");
        assert_eq!(substitute("$Unknown$", "v", 1, 1, 1), "$Unknown$");
    }

    #[test]
    fn template_duration_without_a_period_length_is_an_error() {
        let mpd = r#"<MPD>
  <Period><AdaptationSet mimeType="video/mp4">
    <SegmentTemplate duration="2" timescale="1" media="$Number$.m4s"/>
    <Representation id="v" bandwidth="1000"/>
  </AdaptationSet></Period>
</MPD>"#;
        let err = parse(mpd, &base()).unwrap_err();
        assert!(matches!(err, DashError::Parse(_)), "{err:?}");
    }

    #[test]
    fn identifies_dash_urls_but_not_plain_mp4() {
        assert!(is_dash_url("https://cdn.test/a/manifest.mpd?token=1"));
        assert!(is_dash_url("https://cdn.test/a/MANIFEST.MPD"));
        assert!(!is_dash_url("https://cdn.test/a/movie.mp4"));
        assert!(!is_dash_url("https://cdn.test/a/mpd"));
    }
}
