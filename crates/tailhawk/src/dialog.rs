//! §2.2's Keyboard map and Preferences as **standard modal dialogs** — the owner's direction,
//! 2026-08-24, replacing the overlay sheets that "dumped text on top of the window".
//!
//! ## Why the template is built by hand
//!
//! `DialogBoxIndirectParamW` takes a `DLGTEMPLATE` — a word-aligned run of 16-bit values that
//! resource compilers normally emit. Compiling an `.rc` would mean finding `rc.exe` on every
//! machine and both CI legs, which is exactly the cost `build.rs` refused for the version stamp.
//! The layout is small, documented, and — being pure arithmetic over a `Vec<u16>` — testable
//! word by word, which no `.rc` file is.
//!
//! ## The split
//!
//! [`template`], [`keymap_text`] and [`PrefsChoice`] are the pure half: bytes and strings from
//! inputs, no window anywhere, tested below. [`show_keymap`] and [`show_prefs`] are the view: they
//! hand the finished template to Windows and copy control state in and out, deciding nothing.

use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::UI::Controls::Dialogs::{
    ChooseColorW, CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
};
use windows::Win32::UI::Controls::{
    InitCommonControlsEx, HTREEITEM, ICC_BAR_CLASSES, ICC_LISTVIEW_CLASSES, ICC_TREEVIEW_CLASSES,
    INITCOMMONCONTROLSEX, LIST_VIEW_ITEM_STATE_FLAGS, LVCF_TEXT, LVCF_WIDTH, LVCOLUMNW, LVIF_TEXT,
    LVITEMW, NMCUSTOMDRAW_DRAW_STATE_FLAGS, NMHDR, NMLVCUSTOMDRAW, NMTREEVIEWW,
    TREE_VIEW_ITEM_STATE_FLAGS, TVE_EXPAND, TVGN_CARET, TVGN_CHILD, TVGN_NEXT, TVGN_ROOT,
    TVIF_PARAM, TVIF_STATE, TVIF_TEXT, TVINSERTSTRUCTW, TVINSERTSTRUCTW_0, TVIS_STATEIMAGEMASK,
    TVITEMEXW, TVITEMW, TVI_LAST, TVI_ROOT, TVM_DELETEITEM, TVM_EXPAND, TVM_GETITEMW,
    TVM_GETNEXTITEM, TVM_INSERTITEMW, TVM_SELECTITEM, TVM_SETITEMW, TVN_SELCHANGEDW,
    TVS_CHECKBOXES, TVS_HASBUTTONS, TVS_HASLINES, TVS_LINESATROOT, TVS_SHOWSELALWAYS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateDialogIndirectParamW, CreatePopupMenu, DestroyMenu, DestroyWindow,
    DialogBoxIndirectParamW, EndDialog, GetClientRect, GetDlgItem, GetDlgItemInt, GetDlgItemTextW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, IsWindowVisible, MapDialogRect,
    PostMessageW, SendDlgItemMessageW, SendMessageW, SetDlgItemInt, SetDlgItemTextW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, DLGTEMPLATE, MF_CHECKED,
    MF_STRING, SM_CXVSCROLL, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOW,
    TPM_LEFTALIGN, TPM_RETURNCMD, TPM_TOPALIGN, WINDOW_LONG_PTR_INDEX, WM_CLOSE, WM_COMMAND,
    WM_DESTROY, WM_INITDIALOG, WM_NCDESTROY, WM_NOTIFY,
};

use windows::Win32::Graphics::Gdi::ScreenToClient;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, IsWindowEnabled, SetFocus,
};

use crate::keymap::KeymapSheet;
use crate::prefs;
use tailhawk_core::wizard::{Edge, Role, Test, Wizard};

/// The dialog-manager button ids every dialog shares.
pub const IDOK: u16 = 1;
pub const IDCANCEL: u16 = 2;

/// Control ids, shared across the dialogs — no two of these are up at once.
const ID_THEME: u16 = 100;
const ID_FACE: u16 = 101;
const ID_SIZE: u16 = 102;
const ID_MAP: u16 = 103;
const ID_F_INCLUDE: u16 = 120;
const ID_F_EXCLUDE: u16 = 121;
const ID_F_SCOPE: u16 = 122;
const ID_F_OP: u16 = 123;
const ID_F_VALUE: u16 = 124;
const ID_F_REGEX: u16 = 125;
const ID_F_CASE: u16 = 126;
const ID_F_EXPR: u16 = 127;
const ID_F_STATUS: u16 = 128;
const ID_F_TEMPLATE: u16 = 129;
const ID_F_QUOTE: u16 = 130;
/// The Filter dialog's grid, in dialog units. The label column is sized for the **longest** label
/// — `Expression:` — so that every field can start in one place; sizing it for the shortest is
/// what put the Expression box six units right of the Value box above it.
const F_LABEL_X: i16 = 7;
const F_LABEL_W: i16 = 40;
const F_FIELD_X: i16 = 50;
const F_RIGHT: i16 = 292;
const ID_FIND_WHAT: u16 = 110;
const ID_MATCH_CASE: u16 = 111;
const ID_REGEX: u16 = 112;
const ID_FIND_PREV: u16 = 113;
const ID_FIND_WHOLE: u16 = 114;
const ID_FIND_WRAP: u16 = 115;
const ID_FIND_STATUS: u16 = 116;
/// The Define Format dialog — §6.2 as a real dialog rather than a sheet over the grid.
const ID_W_EXAMPLE: u16 = 140;
const ID_W_FIELDS: u16 = 141;
const ID_W_ROLE: u16 = 142;
const ID_W_NAME: u16 = 143;
const ID_W_BOUNDS: u16 = 144;
const ID_W_SPLIT: u16 = 145;
const ID_W_ADD: u16 = 146;
const ID_W_MERGE: u16 = 147;
const ID_W_REMOVE: u16 = 148;
const ID_W_PATTERN: u16 = 149;
const ID_W_ERROR: u16 = 150;
const ID_W_SAVEAS: u16 = 151;
const ID_W_TEST: u16 = 152;
const ID_W_STATUS: u16 = 153;
const ID_W_PREVIEW: u16 = 154;
/// The Import Layout dialog — §6.3, the Define Format dialog's sibling over the same `Wizard`.
const ID_I_LAYOUT: u16 = 160;
const ID_I_RECOGNISED: u16 = 161;
const ID_I_FOUND: u16 = 162;
const ID_I_USE: u16 = 163;

const ID_G_LINE: u16 = 170;
const ID_G_STATUS: u16 = 171;

const ID_R_LIST: u16 = 180;
const ID_R_ADD: u16 = 181;
const ID_R_REMOVE: u16 = 182;
const ID_R_UP: u16 = 183;
const ID_R_DOWN: u16 = 184;
const ID_R_NAME: u16 = 185;
const ID_R_PATTERN: u16 = 186;
const ID_R_FG: u16 = 187;
const ID_R_BG: u16 = 188;
const ID_R_FGPICK: u16 = 189;
const ID_R_BGPICK: u16 = 190;
const ID_R_ENABLED: u16 = 191;
const ID_R_WHOLE: u16 = 192;
const ID_R_CASE: u16 = 193;
const ID_R_LITERAL: u16 = 194;
const ID_R_ERROR: u16 = 195;
const ID_R_SAVE: u16 = 196;
const ID_R_SET: u16 = 197;
const ID_R_SETNAME: u16 = 198;
const ID_R_NEWSET: u16 = 199;
const ID_R_DELSET: u16 = 200;
const ID_R_APPLYTO: u16 = 201;
const ID_R_MOVETO: u16 = 202;
const ID_R_WHERE: u16 = 203;
const ID_R_PATLABEL: u16 = 204;

/// §12.4's remote sources dialog. A range of its own so a stray id cannot land on the rules
/// editor's controls, which sit immediately below.
const ID_S_TREE: u16 = 210;
const ID_S_REMOVE: u16 = 212;
const ID_S_FAULT: u16 = 220;
const ID_S_CLONE: u16 = 223;
const ID_S_NEW: u16 = 226;
const ID_S_EDIT: u16 = 227;
const ID_S_ADD_TAIL: u16 = 228;
const ID_S_OPEN: u16 = 229;

/// The one-tail editor's controls — its own range beside the source editor's, and for the same
/// reason: it opens on top of the tree and a stray id must not reach the tree's own verbs.
const ID_T_SOURCE: u16 = 330;
const ID_T_NAME: u16 = 331;
const ID_T_QUERY: u16 = 332;
const ID_T_CHOOSE: u16 = 333;
const ID_T_FAULT: u16 = 334;

/// The one-source editor's controls. **Its own range well clear of everything else**, because it
/// is a dialog that opens *on top of* the list and a stray id landing on the list's own controls
/// would be answered by whichever procedure happened to see it first.
const ID_E_NAME: u16 = 300;
const ID_E_URL: u16 = 301;
const ID_E_SETUP: u16 = 304;
const ID_E_MODE_GROUP: u16 = 305;
const ID_E_MODE: u16 = 306;
const ID_E_TOKEN: u16 = 307;
const ID_E_AUTH: u16 = 308;
const ID_E_CLIENT: u16 = 309;
const ID_E_SCOPE: u16 = 310;
const ID_E_SECRET: u16 = 311;
const ID_E_FAULT: u16 = 312;
const ID_E_SERVER_GROUP: u16 = 313;
/// The line that explains whichever box has the focus. See [`Field::help`].
const ID_E_HELP: u16 = 314;
/// What the sign-in half says when the mode needs no boxes at all.
const ID_E_NO_SIGNIN: u16 = 315;
/// The labels of the mode-dependent rows. They have ids because they **move**: the row a box sits
/// on depends on how many boxes the mode before it needed.
const ID_E_L_TOKEN: u16 = 316;
const ID_E_L_AUTH: u16 = 317;
const ID_E_L_CLIENT: u16 = 318;
const ID_E_L_SECRET: u16 = 319;
const ID_E_L_SCOPE: u16 = 320;

/// What a worker posts back to the sources dialog when a **Discover** or a **Test** has finished.
///
/// **Posted, not returned.** One press of **Set up** is several HTTP round trips — six, when
/// discovery has to guess — and `net::send`'s deadlines are measured in seconds, so doing it inside
/// the dialog procedure would freeze the dialog while a reader watched. The worker owns the request and hands
/// back a boxed answer; `lparam` is `Box::into_raw` and the handler takes it back with
/// `Box::from_raw` — once per *delivery*, which is not quite once per allocation: a message still
/// queued when `EndDialog` destroys the window is discarded with the queue, so a reader who presses
/// **Set up** and then Cancel leaks one box. A few hundred bytes — and unlike the version of this
/// that lived on the list dialog, the editor opens and closes repeatedly, so it is once per
/// abandoned press rather than once per run.
const WM_S_PROBED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x50;

/// What one of those workers found, and **the URL it was asked about**.
///
/// **The URL travels with the answer because the answer is only true of that URL.** The probe runs
/// inside a modal dialog now, so the list behind it cannot be clicked — but the reader can retype
/// the URL while six candidate probes run, each with WinHTTP's multi-second deadline, and an answer
/// about the server they have just stopped describing must not be written into the boxes describing
/// the new one. On the list dialog this field guarded something worse: the endpoints discovered for
/// `live` being committed to whichever *row* was selected when they landed.
struct Probed {
    asked: String,
    /// Where the server says it signs people in.
    discovery: crate::pull::Discovery,
    /// What the Loki URL itself answered, with no credential — the half that says whether the
    /// mount prefix is right, which no amount of discovery can tell you.
    reach: crate::pull::Reached,
}

/// §7's filters dialog. Its own range, clear of the sources editor above and the Define Format
/// grid below, so a stray id cannot land on another dialog's control.
const ID_V_LIST: u16 = 230;
const ID_V_TEXT: u16 = 231;
const ID_V_ADD: u16 = 232;
const ID_V_REMOVE: u16 = 233;
const ID_V_INCLUDE: u16 = 234;
const ID_V_EXCLUDE: u16 = 235;
const ID_V_ENABLED: u16 = 236;
const ID_V_APPLY: u16 = 237;
const ID_V_FAULT: u16 = 238;
const ID_V_EDIT: u16 = 239;
/// The rest of §7's dialog, from 260 because the apps picker took 240–245 and the column chooser
/// 250–252 while this one held ten ids.
const ID_V_REGEX: u16 = 260;
const ID_V_CASE: u16 = 261;
const ID_V_REMOVE_ALL: u16 = 262;
const ID_V_UP: u16 = 263;
const ID_V_DOWN: u16 = 264;
const ID_V_ON_INCLUDE: u16 = 265;
const ID_V_ON_EXCLUDE: u16 = 266;
const ID_V_OFF_INCLUDE: u16 = 267;
const ID_V_OFF_EXCLUDE: u16 = 268;
const ID_V_ALL: u16 = 269;
const ID_V_ANY: u16 = 270;

/// The Filters dialog's own grid, in dialog units.
const V_DIALOG_W: i16 = 420;
const V_DIALOG_H: i16 = 276;
const V_LEFT: i16 = 7;
const V_FIELD_X: i16 = 61;
const V_LIST_W: i16 = 300;
const V_VERB_X: i16 = 313;
const V_VERB_W: i16 = 100;
/// The four bulk buttons sit two by two under the list — enable and disable down, include and
/// exclude across — because at one row of four the longest of them does not fit its button.
const V_BULK_W: i16 = 148;
/// The Define Format dialog's grid, in dialog units — as [`F_FIELD_X`] and friends are the
/// Filter dialog's.
const W_LEFT: i16 = 7;
const W_RIGHT: i16 = 413;
const W_BUTTON_X: i16 = 313;
const W_BUTTON_W: i16 = 100;
/// The most preview rows the dialog lists. `MAX_SAMPLES` is 200; a list view holds them all
/// without complaint, and the scrollbar is the honest way to say how many there are.
const W_PREVIEW_ROWS: usize = tailhawk_core::wizard::MAX_SAMPLES;

/// `DWLP_USER` — the per-dialog slot the data pointer rides in. Both targets are 64-bit, so the
/// two slots before it are eight bytes each.
const DWLP_USER: i32 = 16;

const CB_ADDSTRING: u32 = 0x0143;
const CB_RESETCONTENT: u32 = 0x014B;
const CB_GETCURSEL: u32 = 0x0147;
const CB_SETCURSEL: u32 = 0x014E;
const EM_SETTABSTOPS: u32 = 0x00CB;
const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;

/// The predefined dialog control classes, by the ordinals `DLGTEMPLATE` names them with.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Class {
    Button,
    Edit,
    Static,
    ComboBox,
    /// A window class by **name**. The four above are the pre-defined dialog classes and have
    /// ordinals; the common controls — a list view, say — have none, and a template names them.
    Named(&'static str),
}

impl Class {
    /// The pre-defined ordinal, or `None` for a class the template must spell out.
    fn ordinal(self) -> Option<u16> {
        match self {
            Class::Button => Some(0x0080),
            Class::Edit => Some(0x0081),
            Class::Static => Some(0x0082),
            Class::ComboBox => Some(0x0085),
            Class::Named(_) => None,
        }
    }
}

/// One control in a template: geometry in dialog units, and the style bits beyond
/// `WS_CHILD | WS_VISIBLE`, which every control gets.
pub struct Item {
    pub class: Class,
    pub text: String,
    pub id: u16,
    pub x: i16,
    pub y: i16,
    pub w: i16,
    pub h: i16,
    pub style: u32,
}

impl Item {
    pub fn new(class: Class, text: &str, id: u16, at: (i16, i16, i16, i16), style: u32) -> Self {
        Self {
            class,
            text: text.to_owned(),
            id,
            x: at.0,
            y: at.1,
            w: at.2,
            h: at.3,
            style,
        }
    }
}

fn push_u32(words: &mut Vec<u16>, v: u32) {
    words.push((v & 0xFFFF) as u16);
    words.push((v >> 16) as u16);
}

fn push_wsz(words: &mut Vec<u16>, s: &str) {
    words.extend(s.encode_utf16());
    words.push(0);
}

/// A whole `DLGTEMPLATE` as the words Windows reads: centred, modal-framed, captioned, in the
/// 8-point shell dialog font. Every item is aligned to a DWORD boundary, which is the one layout
/// rule a miscount breaks silently.
pub fn template(title: &str, w: i16, h: i16, items: &[Item]) -> Vec<u16> {
    template_with(title, w, h, items, 0)
}

/// [`template`], plus any window styles the dialog needs of its own — `WS_THICKFRAME` for one
/// that can be resized. The base style is the same, so a caller adds rather than restates.
pub fn template_with(title: &str, w: i16, h: i16, items: &[Item], extra: u32) -> Vec<u16> {
    const WS_POPUP: u32 = 0x8000_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const DS_MODALFRAME: u32 = 0x80;
    const DS_CENTER: u32 = 0x0800;
    template_styled(
        title,
        w,
        h,
        items,
        WS_POPUP | WS_CAPTION | WS_SYSMENU | DS_MODALFRAME | DS_CENTER | extra,
        0,
    )
}

/// The one encoder both templates share: `style` beyond `DS_SETFONT`, which every template here
/// sets, and the extended style.
fn template_styled(title: &str, w: i16, h: i16, items: &[Item], style: u32, ex: u32) -> Vec<u16> {
    const DS_SETFONT: u32 = 0x40;
    const WS_CHILD_VISIBLE: u32 = 0x5000_0000;

    let mut t = Vec::new();
    push_u32(&mut t, style | DS_SETFONT);
    push_u32(&mut t, ex);
    t.push(items.len() as u16);
    t.push(0);
    t.push(0);
    t.push(w as u16);
    t.push(h as u16);
    t.push(0); // no menu
    t.push(0); // the standard dialog class
    push_wsz(&mut t, title);
    t.push(8); // point size, then the face DS_SETFONT promises
    push_wsz(&mut t, "MS Shell Dlg");
    for item in items {
        if t.len() % 2 == 1 {
            t.push(0);
        }
        push_u32(&mut t, WS_CHILD_VISIBLE | item.style);
        push_u32(&mut t, 0);
        t.push(item.x as u16);
        t.push(item.y as u16);
        t.push(item.w as u16);
        t.push(item.h as u16);
        t.push(item.id);
        match item.class {
            Class::Named(name) => push_wsz(&mut t, name),
            other => {
                t.push(0xFFFF);
                t.push(
                    other
                        .ordinal()
                        .expect("a class with no name has an ordinal"),
                );
            }
        }
        push_wsz(&mut t, &item.text);
        t.push(0); // no creation data
    }
    t
}

/// The keyboard map flattened for a read-only edit control: one `keys<TAB>what` line per binding,
/// headings on their own lines, sections separated by a blank line, CRLF throughout because an
/// edit control shows `\n` alone as a box.
pub fn keymap_text(sheet: &KeymapSheet) -> String {
    let mut text = String::new();
    for (i, section) in sheet.sections.iter().enumerate() {
        if i > 0 {
            text.push_str("\r\n");
        }
        text.push_str(&section.heading);
        text.push_str("\r\n");
        for row in &section.rows {
            text.push_str(&row.keys);
            text.push('\t');
            text.push_str(&row.what);
            text.push_str("\r\n");
        }
    }
    text
}

/// What the Preferences dialog edits, in and out. Built by [`PrefsChoice::of`] from what is in
/// force; [`show_prefs`] copies it into the controls and, on OK, back out with `accepted` set.
#[derive(Clone)]
pub struct PrefsChoice {
    pub themes: Vec<String>,
    pub theme: usize,
    pub faces: Vec<String>,
    pub face: usize,
    pub size: u16,
    pub accepted: bool,
}

impl PrefsChoice {
    /// The current appearance as combo-box lists and selections. A face in use but not installed
    /// — saved on another machine — still has to be shown, so it joins the list at the top; the
    /// alternative is a dialog whose font box silently names some other font.
    pub fn of(theme_name: &str, face: &str, size: u16, installed: Vec<String>) -> Self {
        let themes: Vec<String> = prefs::THEMES.iter().map(|s| (*s).to_owned()).collect();
        let theme = themes.iter().position(|t| t == theme_name).unwrap_or(0);
        let mut faces = installed;
        let face = match faces.iter().position(|f| f == face) {
            Some(at) => at,
            None => {
                faces.insert(0, face.to_owned());
                0
            }
        };
        Self {
            themes,
            theme,
            faces,
            face,
            size,
            accepted: false,
        }
    }
}

fn wsz(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The roles the Define Format dialog offers, in combo order — §6.2's `Roles` row as a list a
/// standard control can show. `Named` last, because it is the one that needs the Name box beside
/// it and the order should not make that a surprise.
pub const FORMAT_ROLES: &[(&str, Role)] = &[
    ("Timestamp", Role::Timestamp),
    ("Severity", Role::Severity),
    ("Message", Role::Message),
    ("Ignore", Role::Discard),
    ("Column…", Role::Named),
];

/// The label a role carries in the dialog, and in the field list's Role column.
pub fn role_label(role: Role) -> &'static str {
    FORMAT_ROLES
        .iter()
        .find(|(_, r)| *r == role)
        .map_or("Column…", |(label, _)| label)
}

/// One row of the Define Format dialog's field list.
pub struct FormatFieldRow {
    /// The span of the example this field covers, shown literally — a field the user cannot read
    /// is a field they cannot judge, and the example above is too wide to count characters in.
    pub text: String,
    pub role: String,
    /// The DSL token this field becomes: `<ts>`, `<level>`, `<message>`, `<_>`, or `<name>`.
    pub token: String,
}

/// §6.2's fields as the rows the list shows — **pure**, so the one mapping the whole dialog rests
/// on is testable without a window.
///
/// A wizard built from a pasted layout has no example and therefore no fields; it answers with an
/// empty list rather than a wrong one.
pub fn format_field_rows(wizard: &Wizard) -> Vec<FormatFieldRow> {
    let Some(example) = wizard.example() else {
        return Vec::new();
    };
    wizard
        .fields()
        .iter()
        .map(|f| FormatFieldRow {
            text: example
                .get(f.start..f.end)
                .unwrap_or_default()
                .replace('\t', "→"),
            role: role_label(f.role).to_owned(),
            token: f.token(),
        })
        .collect()
}

/// The preview grid as text: the tested column titles, then one row per sample — `None` where the
/// format did not match that line, which the dialog shows as a struck-through row rather than
/// silently skipping it.
pub fn format_preview(test: &Test, samples: &[String], most: usize) -> Vec<Option<Vec<String>>> {
    test.rows
        .iter()
        .enumerate()
        .take(most)
        .map(|(i, row)| {
            let line = samples.get(i)?;
            Some(
                row.as_ref()?
                    .iter()
                    .map(|span| {
                        span.as_ref()
                            .map_or(String::new(), |s| line[s.clone()].to_owned())
                    })
                    .collect(),
            )
        })
        .collect()
}

/// §6.3's paste box before anything is in it. Not a fault: reporting "nothing pasted" in the error
/// colour before the user has done anything reads as a failure they caused.
pub const IMPORT_HINT: &str =
    "paste a layout from your logging config — Serilog outputTemplate, NLog layout, log4net pattern";

/// What the Import Layout dialog prints after "Recognised as" — the language, the hint on an empty
/// box, or why the paste was not placed.
pub fn recognised_label(layout: &str) -> String {
    if layout.trim().is_empty() {
        return IMPORT_HINT.to_owned();
    }
    match tailhawk_core::wizard::recognise(layout) {
        Ok(language) => tailhawk_core::wizard::language_label(language).to_owned(),
        Err(why) => why,
    }
}

/// How many earlier findings came out of the same config file as `selected`.
///
/// [`Wizard::from_found`] numbers a second layout **within one file**, so it needs this and not
/// the list's own index: numbering by the index would call the only layout in the second file its
/// own second, and that number becomes the definition's name and the compiled format's id.
pub fn nth_in_file(found: &[tailhawk_core::template::Found], selected: usize) -> usize {
    let Some(chosen) = found.get(selected) else {
        return 0;
    };
    found[..selected]
        .iter()
        .filter(|f| f.source == chosen.source)
        .count()
}

/// One row of the Import Layout dialog's findings list.
pub struct ImportFoundRow {
    /// The config file's own name — the path is context, the file is the identity.
    pub file: String,
    pub language: String,
    pub layout: String,
}

/// §6.3's folder scan as the rows the list shows — the file, what language its layout is in, and
/// the layout itself, so the choice is made by reading rather than by guessing from a filename.
pub fn import_found_rows(found: &[tailhawk_core::template::Found]) -> Vec<ImportFoundRow> {
    found
        .iter()
        .map(|f| ImportFoundRow {
            file: f
                .source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            language: tailhawk_core::wizard::language_label(f.language).to_owned(),
            layout: f.template.clone(),
        })
        .collect()
}

/// The byte offset into `s` that a Win32 edit control's caret position names.
///
/// **The two count different things.** `EM_GETSEL` answers in UTF-16 code units, because that is
/// what the control holds; [`Wizard`] takes byte offsets into UTF-8, and insists they land on a
/// character boundary. On an ASCII log line the two are the same number, which is exactly why this
/// is a function with a test rather than a cast — the first line with an em dash in it would
/// otherwise put a field boundary in the middle of a character and be refused with a message about
/// character boundaries that names nothing the user did.
///
/// A position past the end clamps to the end, as a caret at the end of the text does.
pub fn byte_at_utf16(s: &str, units: usize) -> usize {
    let mut seen = 0usize;
    for (at, ch) in s.char_indices() {
        if seen >= units {
            return at;
        }
        seen += ch.len_utf16();
    }
    s.len()
}

/// The line above the preview: why nothing compiled, or how much of the sample matched.
pub fn format_status(test: Option<&Test>) -> String {
    match test {
        None => "not tested yet — Test previews the next 200 lines".to_owned(),
        Some(t) => match (&t.error, t.rate()) {
            (Some(why), _) => why.clone(),
            (None, None) => "no sample lines to preview".to_owned(),
            (None, Some(rate)) => format!(
                "{} of {} matched ({:.0}%)",
                t.matched,
                t.rows.len(),
                rate * 100.0
            ),
        },
    }
}

/// The operators the Filter dialog offers over a column, in combo order. Each writes §7.2 text;
/// the first and last two write the function forms, the middle the comparison forms.
pub const FILTER_OPS: &[&str] = &[
    "contains",
    "equals",
    "does not equal",
    "less than",
    "at most",
    "greater than",
    "at least",
    "like",
    "starts with",
    "ends with",
    "is one of",
    "is empty",
    "is not empty",
];

/// How many of [`FILTER_OPS`] apply to the whole record: *is one of*, *is empty* and *is not
/// empty* ask about a column, so the op list is this long while the scope is *(any column)*.
pub const FILTER_OPS_ANY: usize = 10;

/// The operators that take no value, so the value field has nothing to say and is greyed.
pub fn op_takes_no_value(op: usize) -> bool {
    op >= 11
}

/// The items of a comma list as typed for *is one of*: split on the commas outside double
/// quotes, trimmed, the quotes around an item taken off (the composer puts its own back), empty
/// items dropped — so `"Smith, John", Jane` is two items and not three.
pub fn split_list(value: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut item = String::new();
    let mut quoted = false;
    for c in value.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => {
                items.push(std::mem::take(&mut item));
            }
            c => item.push(c),
        }
    }
    items.push(item);
    items
        .iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The regex templates the composer offers over the whole record, in combo order. The first is
/// no template at all: the value rides as typed. The next four write a pattern from the words
/// typed; the last three name a shape and read nothing.
pub const REGEX_TEMPLATES: &[&str] = &[
    "(no template)",
    "any of these words",
    "starts with this text",
    "ends with this text",
    "a status like 4xx or 503",
    "an IPv4 address",
    "a GUID",
    "a timestamp",
];

/// The templates that name a shape and ignore the value box, which is greyed while one is chosen.
pub fn template_takes_no_value(template: usize) -> bool {
    template >= 5
}

/// The value [`compose_filter`] is handed: what was typed, or the pattern a template writes from
/// it. A template has meaning only where §7.2 runs a regex — the whole record, with *Regular
/// expression* ticked — and anywhere else the value is what it was.
///
/// **A template treats the value as the words it names, not as a regex**: *starts with this text*
/// over `C:\Temp` writes `^C:\\Temp`, which is the mistake a hand-written pattern over a path
/// makes most. The expression line stays editable for the reader who meant a regex.
pub fn composer_value(column: Option<&str>, regex: bool, template: usize, value: &str) -> String {
    if column.is_some() || !regex || template == 0 {
        return value.to_owned();
    }
    let escape = tailhawk_core::search::Pattern::escape;
    let alternatives = |items: Vec<String>| {
        if items.is_empty() {
            String::new()
        } else {
            format!("({})", items.join("|"))
        }
    };
    let text = value.trim();
    match template {
        1 => alternatives(
            split_list(value)
                .iter()
                .map(|w| bounded(w, escape(w)))
                .collect(),
        ),
        2 if text.is_empty() => String::new(),
        2 => format!("^{}", escape(text)),
        3 if text.is_empty() => String::new(),
        3 => format!("{}$", escape(text)),
        4 => alternatives(
            split_list(value)
                .iter()
                .map(|w| bounded(w, status_range(w)))
                .collect(),
        ),
        5 => r"\b(?:\d{1,3}\.){3}\d{1,3}\b".to_owned(),
        6 => r"\b[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\b"
            .to_owned(),
        7 => r"\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2}".to_owned(),
        _ => value.to_owned(),
    }
}

/// A word's pattern, bounded where the word has an edge to bound: `\b` is a boundary between
/// a word character and not one, so a `\b` beside `(retry)` or `[ERROR]` would match nothing
/// — the review's case — and a list of words is bounded item by item rather than as a group.
fn bounded(word: &str, pattern: String) -> String {
    let edge = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
    let before = if edge(word.chars().next()) { r"\b" } else { "" };
    let after = if edge(word.chars().next_back()) {
        r"\b"
    } else {
        ""
    };
    format!("{before}{pattern}{after}")
}

/// One item of *a status like 4xx or 503*: the item escaped, with each `x` a digit, so `404`,
/// `5xx` and `40x` sit in one list.
fn status_range(item: &str) -> String {
    tailhawk_core::search::Pattern::escape(item).replace(['x', 'X'], r"\d")
}

/// Whether the value box already holds the quoted form of its own text, so *Quote text* has
/// nothing to do: quoting twice would quote the quotes (`a\.b` to `a\\\.b`), and the button is
/// greyed instead. Empty text and text with nothing to quote count as quoted.
pub fn is_quoted(value: &str) -> bool {
    let mut plain = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(&next) = chars.peek() {
                if !(next.is_ascii_alphanumeric() || next == '_') {
                    plain.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        plain.push(c);
    }
    tailhawk_core::search::Pattern::escape(&plain) == value
}

/// Which of the composer's helpers are live — the value box, the Template row, *Quote text* —
/// for the choices as they stand. A template runs only where §7.2 runs a regex, the whole
/// record with *Regular expression* ticked; a shape template and the two empties read no
/// value; *Quote text* quotes only what a template has not already quoted, and only once.
pub fn composer_enabling(
    any_column: bool,
    regex: bool,
    op: usize,
    template: usize,
    value: &str,
) -> (bool, bool, bool) {
    let templated = any_column && regex;
    (
        !op_takes_no_value(op) && !(templated && template_takes_no_value(template)),
        templated,
        templated && template == 0 && !is_quoted(value),
    )
}

/// What the Go to line dialog makes of what has been typed, before anything is jumped to.
///
/// **`Ctrl+G` had no surface of its own until this dialog.** It opened the command palette and
/// leaned on that palette's rule that a query of only digits offers *Go to line N* — so the
/// binding lived inside a surface whose whole purpose was something else, and when the palette
/// was deleted go-to-line would have gone silently with it. `UI-DESIGN.md` §2.2 had listed
/// `Go to line…  Ctrl+G` as a menu entry with an ellipsis all along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoTo {
    /// Nothing typed yet: *Go* is disabled, and there is nothing to complain about.
    Empty,
    /// Not a number.
    NotANumber,
    /// Zero. Lines are numbered from one, and saying so is more use than refusing.
    BelowFirst,
    /// Past the end, carrying the last line there is — *Go* offers that rather than refusing,
    /// which is what `Document::go_to_line`'s own clamp already does.
    Beyond(u64),
    /// A line the file has.
    At(u64),
}

/// Reads the box. `total` is the file's line count.
pub fn go_to_target(text: &str, total: u64) -> GoTo {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return GoTo::Empty;
    }
    if !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return GoTo::NotANumber;
    }
    // Digits that overflow a `u64` are not gibberish — they are a number past the end, and
    // answering `NotANumber` for a line of nines would be the dialog lying about what was typed.
    match trimmed.parse::<u64>() {
        Ok(0) => GoTo::BelowFirst,
        Ok(n) if n > total => GoTo::Beyond(total),
        Ok(n) => GoTo::At(n),
        Err(_) => GoTo::Beyond(total),
    }
}

/// The line *Go* would jump to, or `None` when there is nothing to jump to.
pub fn go_to_line_of(target: GoTo) -> Option<u64> {
    match target {
        GoTo::At(n) => Some(n),
        GoTo::Beyond(last) if last > 0 => Some(last),
        _ => None,
    }
}

/// The line under the box. Empty when there is nothing worth saying — a dialog that comments on
/// every keystroke teaches the user to stop reading it.
pub fn go_to_status(target: GoTo, total: u64) -> String {
    match target {
        GoTo::Empty | GoTo::At(_) => String::new(),
        GoTo::NotANumber => "Type a line number.".to_owned(),
        GoTo::BelowFirst => "Lines are numbered from 1.".to_owned(),
        GoTo::Beyond(0) => "The file has no lines.".to_owned(),
        GoTo::Beyond(last) => format!("The file ends at line {last}, and Go will jump there. (Typed a line past the end of {total}.)"),
    }
}

/// The rules editor's grid, in dialog units.
const R_LEFT: i16 = 7;
/// Where the rule list starts, under the row that names the set.
const R_TOP: i16 = 25;
const R_LIST_W: i16 = 300;
const R_VERB_X: i16 = 313;
const R_VERB_W: i16 = 100;
const R_FIELD_X: i16 = 55;

/// The sources dialog's own size, in dialog units, named so the template and the test that walks it
/// cannot disagree.
///
/// **It is a third of what it was, because the fields have gone.** The owner, 2026-10-21, on the
/// form that carried them: *"I dont really understand the screen you have created, the discover
/// button is just sitting there, and all the fields next to it."* This dialog is the list and its
/// verbs; everything a source *is* now belongs to the one that edits it.
const S_DIALOG_W: i16 = 420;
/// The height, for the reason [`S_DIALOG_W`] gives.
const S_DIALOG_H: i16 = 165;
/// How wide the verb column is, and how far from the left edge it starts.
///
/// **It is eighty because sixty was misread, not because sixty was wrong.** On 2026-10-22 a
/// screenshot looked as though `New source…`, `Add tail…` and `Edit…` were drawing with the
/// ellipsis clipped off — `New source.` — and the column was widened for it. At four times zoom
/// every one of those buttons has whitespace to spare on both sides: the trailing mark is `…`
/// itself, which is **one** character (U+2026) whose three dots merge into a dash at that size.
/// Nothing was ever cut.
///
/// What is kept is the derivation rather than the number: a column sized from the dialog's own
/// width, with the tree taking what is left, is better than the three loose literals it replaced —
/// and six verbs deserve a deliberate width. The twenty units come off the tree; the right margin
/// is unchanged at 7.
const S_VERB_W: i16 = 80;
const S_VERB_X: i16 = S_DIALOG_W - S_VERB_W - 7;
/// What is left for the tree and the two lines of prose, once the verbs have their column.
const S_BODY_W: i16 = S_VERB_X - 7 - 6;

/// The remote-sources tree, in dialog units — pure, so the template walk checks it without a
/// window.
///
/// **A tree of sources with their tails underneath**, which is the owner's shape, 2026-10-21:
/// *"instead of a simple list, we would have a list of sources, each of which might be a node on a
/// tree with the tails unerneath them. Then the user can either add a new source, or can add a tail
/// to the source."* He approved it the same day: *"yes, that looks good"*.
///
/// **The verbs, and nothing else on this dialog.** The owner, having rejected a form with eleven
/// fields on it: *"I think the user interface should really be either a first dialig that simply has
/// the list, with new, edit delete buttons, and a close. and then new brings up a dialog that
/// guides the user through the setup, and edit allows editing"*. He chose that over a
/// list-and-details split *"as it allows diferent paths and guides the user better"* — which is the
/// whole argument: **New** can guide and **Edit** can be a form, and they do not have to be one
/// screen.
///
/// **`Edit…` and `Delete` act on either kind of row; `New source…` and `Add tail…` are the two
/// doors in.** One verb that means "new something" and asks which would be a dialog asking a
/// question the reader has already answered by what they clicked.
///
/// **Modal, where the rules editor is modeless, and the reason is the same one read the other way.**
/// §5 wants the rules editor non-modal because the grid underneath *is* its preview. A source has no
/// preview: nothing in the window changes as you pick one from a tree.
fn sources_dialog_items() -> Vec<Item> {
    let verb = |text: &str, id: u16, row: i16| {
        Item::new(
            Class::Button,
            text,
            id,
            (S_VERB_X, 7 + row * 17, S_VERB_W, 14),
            WS_TABSTOP,
        )
    };
    vec![
        Item::new(
            Class::Static,
            "Which log servers can Tailhawk tail, and what does each one show?",
            0xFFFF,
            (7, 7, S_BODY_W, 9),
            0,
        ),
        Item::new(
            Class::Named("SysTreeView32"),
            "",
            ID_S_TREE,
            (7, 20, S_BODY_W, 120),
            // **`TVS_CHECKBOXES` must be set before any item is inserted**, which is why it is in
            // the template rather than applied afterwards — the control builds its state image
            // list when the style first appears, and items added before that never get one. The
            // boxes go on the **tails only**; `sources_fill` clears the state image on every source
            // row, because the owner was explicit on 2026-10-22: *"the checkboxes sshould be on
            // the tails, not the sources"*. A server is not a thing you start.
            WS_BORDER
                | WS_TABSTOP
                | TVS_CHECKBOXES
                | TVS_HASBUTTONS
                | TVS_HASLINES
                | TVS_LINESATROOT
                | TVS_SHOWSELALWAYS,
        ),
        // `New source…`, `Add tail…` and `Edit…` carry the ellipsis Windows uses for a command that
        // asks for more before it acts; `Clone` and `Delete` do not, because they act at once.
        // **`Open` is first because it is what the dialog is usually for.** The owner, 2026-10-22:
        // *"there should also be an open option when a tail is selected"*. The rest read as the
        // two doors in, then the three things you do to a row that exists.
        verb("&Open", ID_S_OPEN, 1),
        verb("&New source…", ID_S_NEW, 2),
        verb("&Add tail…", ID_S_ADD_TAIL, 3),
        verb("&Edit…", ID_S_EDIT, 4),
        verb("C&lone", ID_S_CLONE, 5),
        verb("&Delete", ID_S_REMOVE, 6),
        // The fault line keeps the position it had: what is wrong with the **set**, which is what
        // no single row can see — two sources sharing a name, two tails sharing one, or a tail
        // reading a server that is not there.
        Item::new(Class::Static, "", ID_S_FAULT, (7, 146, S_BODY_W, 9), 0),
        Item::new(
            Class::Button,
            "&Close",
            IDCANCEL,
            (S_VERB_X, 144, S_VERB_W, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
    ]
}

/// What the sources dialog is handed and hands back.
///
/// **The secrets travel in this, not in the editor's rows**, and only in one direction: `store` is
/// what the user typed and the shell must put in Credential Manager; `forget` is the names of
/// sources they deleted, whose credentials must go with them. Nothing here ever carries a secret
/// *read* from the store — see `sourceset`'s module note.
pub struct SourcesEdit {
    /// The rows, and **every credential decision of the sitting** — what was typed, what was
    /// renamed, what was deleted — carried on the row it belongs to, so that
    /// `Editor::secret_plan` can say what the store should do once Close is pressed. Three lists
    /// of names lived here until 2026-10-26 and the shell reconciled them against the surviving
    /// names; a renamed source lost the secret typed for it, because the name it was typed under
    /// had not survived. The row had.
    pub editor: tailhawk_core::sourceset::Editor,
    pub accepted: bool,
    /// The names of the tails `Open` was pressed on, for the shell to start once the dialog has
    /// gone and the settings are written.
    pub open: Vec<String>,
}

/// A probe's verdict, with the URL named when it is no longer the one in the box.
///
/// **Pure, because it is the sentence a reader acts on.** An answer that arrived about a URL they
/// have since changed is still worth saying — they asked for it — but saying it bare would read as
/// a verdict on what is in front of them now.
fn said_about(said: &str, asked: &str, still_asking: bool) -> String {
    if still_asking {
        return said.to_owned();
    }
    format!("{said} (about {asked} — no longer the URL above.)")
}

/// Reads a dialog field.
fn dlg_text(hdlg: HWND, id: u16) -> String {
    let mut buf = [0u16; 1024];
    let len = unsafe { GetDlgItemTextW(hdlg, i32::from(id), &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len.min(buf.len())])
}

/// Writes a dialog field.
fn set_dlg_text(hdlg: HWND, id: u16, text: &str) {
    let w = wsz(text);
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(id), PCWSTR(w.as_ptr()));
    }
}

thread_local! {
    /// Suppresses the notifications that this dialog's own writes fire, for the reason
    /// `RULES_QUIET`, `FORMAT_QUIET` and `APPS_QUIET` exist — and this dialog was the one that
    /// never got one.
    ///
    /// **What it suppresses here is `TVN_SELCHANGEDW`, not `EN_CHANGE`.** This dialog has had no
    /// edit control since it became a tree: `tv_reset` and `tv_select` make the control report a
    /// selection change, synchronously, in the middle of a fill that is reading the editor the
    /// handler would take a second reference to. The `EN_CHANGE` story below is the history of the
    /// flag rather than its present job, and it is kept because it is the reason the flag is
    /// trusted.
    ///
    /// **What it cost was a client secret**, in the version of this dialog that carried the fields
    /// itself — the one the owner rejected on 2026-10-21. `sources_show` cleared the secret box, the
    /// only handler
    /// for that box is unconditional, and `set_secret("")` is the editor's deliberate encoding of
    /// *this source has no secret* — so OK reached `secrets::forget` and `CredDeleteW` for a
    /// credential nobody had touched. Select `dev`, type its secret, click `live`, press OK, and
    /// `live`'s stored secret was deleted; the Secret column still read "stored" throughout,
    /// because that flag is read from the store once when the dialog opens. It contradicted
    /// `sourceset`'s own promise that editing a source must not silently wipe a credential.
    ///
    /// A `thread_local` rather than a field of [`SourcesEdit`] for the reason `RULES_QUIET` gives:
    /// a `&mut SourcesEdit` and the pointer the re-entry reads out of `DWLP_USER` alias, and the
    /// optimiser may drop a store it can prove nobody reads through that reference. Checking the
    /// flag *before* `sources_state` is what keeps the re-entry from taking that second `&mut`.
    static SOURCES_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `write`, with every notification it provokes marked as the dialog's own.
///
/// **It restores rather than clears**, so one of these inside another does not un-quiet the outer
/// region on its way out — which is what a nested fill would have done, and the whole point of the
/// flag is that nothing between the two writes may take a reference.
fn sources_quietly<R>(write: impl FnOnce() -> R) -> R {
    let was = SOURCES_QUIET.with(|q| q.replace(true));
    let out = write();
    SOURCES_QUIET.with(|q| q.set(was));
    out
}

/// Fills the tree from the editor's nodes, keeping the selection.
///
/// **Every source is expanded.** A collapsed tree hides exactly the thing the reader came to see,
/// and with one server and three tails there is nothing to be gained by folding it; the buttons and
/// the lines are there for a set large enough to want them.
fn sources_fill(hdlg: HWND, edit: &tailhawk_core::sourceset::Editor) {
    let Ok(tree) = (unsafe { GetDlgItem(hdlg, i32::from(ID_S_TREE)) }) else {
        return;
    };
    tv_reset(tree);
    let chosen = edit.chosen();
    // The handle of each source, by its own index, so a tail can be hung from the one it reads.
    // `the_nodes_come_back_in_an_order_the_tree_can_fill_in_one_pass` is what lets this be one
    // pass: every source arrives in index order, before any of its children.
    let mut parents: Vec<HTREEITEM> = Vec::with_capacity(edit.sources().len());
    let mut land: Option<HTREEITEM> = None;
    for node in edit.nodes() {
        let label = tailhawk_core::sourceset::node_label(&node);
        // **The row comes from the node and is never counted.** It was counted, in drawing order,
        // until it was found by re-reading the diff — and `nodes()` groups tails under their
        // source rather than emitting them in index order, so with two sources whose tails
        // interleave, a click on one row acted on another: `Edit…` edited the wrong tail and
        // `Delete` deleted the wrong one. A tail whose source is absent arrives with `under: None`
        // and hangs at the root, which is why the parent is looked up rather than assumed.
        let parent = node.under.and_then(|under| parents.get(under).copied());
        let item = tv_item(tree, parent, &label, node.at.packed());
        if let tailhawk_core::sourceset::Chosen::Source(at) = node.at {
            if parents.len() == at {
                parents.push(item);
            }
            // **The box comes off the servers.** `TVS_CHECKBOXES` puts one on every row, and a
            // server is not a thing you start — ticking one would mean nothing and inviting it
            // would be a question with no answer.
            tv_no_checkbox(tree, item);
        }
        if node.at == chosen {
            land = Some(item);
        }
    }
    for parent in &parents {
        tv_expand(tree, *parent);
    }
    if let Some(item) = land {
        tv_select(tree, item);
    }
}

/// Greys the verbs that need a row when there is none, and the two that need a particular kind.
///
/// **`Add tail…` needs a source chosen or a tail chosen**, because "add a tail to this" means the
/// same thing either way — see `Editor::chosen_source`. The other three need any row at all.
fn sources_verbs(hdlg: HWND, edit: &tailhawk_core::sourceset::Editor) {
    use tailhawk_core::sourceset::Chosen;
    let anything = edit.chosen() != Chosen::Nothing;
    let enable = |id: u16, on: bool| {
        if let Ok(button) = unsafe { GetDlgItem(hdlg, i32::from(id)) } {
            let _ = unsafe { EnableWindow(button, on) };
        }
    };
    // Edit, Clone and Delete all need a row, of either kind.
    for id in [ID_S_EDIT, ID_S_CLONE, ID_S_REMOVE] {
        enable(id, anything);
    }
    // **`Add tail…` needs a source chosen or a tail chosen**, because "add a tail to this" means
    // the same thing either way — see `Editor::chosen_source`.
    enable(ID_S_ADD_TAIL, edit.chosen_source().is_some());
    // **`Open` needs something to open**, which is a ticked box or a selected tail and never a
    // source: `tails_to_open` is the decision and this only greys on its answer.
    let ticked = sources_ticked(hdlg);
    enable(
        ID_S_OPEN,
        !tailhawk_core::sourceset::tails_to_open(&ticked, edit.chosen()).is_empty(),
    );
}

/// Which tails are ticked, read off the control rather than mirrored into the model.
///
/// **The tree already holds this and holds it correctly**, so a second copy in the editor would be
/// a second thing to keep in step — and the one notification that reports a check change
/// (`TVN_ITEMCHANGED`) is answered by the same procedure that would be writing the copy. Reading it
/// when it is wanted is both simpler and the version that cannot drift.
fn sources_ticked(hdlg: HWND) -> Vec<usize> {
    use tailhawk_core::sourceset::Chosen;
    let Ok(tree) = (unsafe { GetDlgItem(hdlg, i32::from(ID_S_TREE)) }) else {
        return Vec::new();
    };
    tv_checked(tree)
        .into_iter()
        .filter_map(|data| match Chosen::unpack(data) {
            Chosen::Tail(at) => Some(at),
            _ => None,
        })
        .collect()
}

/// **New source…** — one source's screen over an empty draft.
///
/// **Nothing of the tree is borrowed while the nested dialog runs.** It pumps a modal loop of its
/// own, during which this procedure can be re-entered by a paint or a notification; a `&mut
/// SourcesEdit` held across it would be a second one taken from underneath the first.
fn sources_new(hdlg: HWND) {
    // **`New source…` guides; `Edit…` is a form.** The owner, 2026-10-21: *"new brings up a dialog
    // that guides the user through the setup, and edit allows editing"* — and he chose that over a
    // list-and-details split *"as it allows diferent paths and guides the user better"*. Changing
    // one field of a working source should not be four pages of ceremony, and by then every answer
    // the guided setup gathers has already been given.
    let mut setup = SourceSetup::new();
    if !show_source_setup(hdlg, &mut setup) {
        return;
    }
    let source = setup.draft.into_source();
    let Some(data) = sources_state(hdlg) else {
        return;
    };
    let data = unsafe { &mut *data };
    if !data.editor.add_source(source) {
        set_dlg_text(
            hdlg,
            ID_S_FAULT,
            "There is no room for another source — 64 is the limit.",
        );
        return;
    }
    if let Some(secret) = setup.draft.secret.clone() {
        data.editor.secret_typed(secret);
    }
    sources_redraw(hdlg, data);
    // **A source with no tails shows nothing**, so the last page offers one and this is where the
    // offer is honoured — after the source exists, because a tail names the source it reads.
    if setup.then_add_tail {
        sources_add_tail(hdlg);
    }
}

/// **Add tail…** — a tail's screen over an empty draft, against the chosen source.
fn sources_add_tail(hdlg: HWND) {
    let (of, taken) = {
        let Some(data) = sources_state(hdlg) else {
            return;
        };
        let data = unsafe { &*data };
        let Some(at) = data.editor.chosen_source() else {
            return;
        };
        let Some(source) = data.editor.source(at) else {
            return;
        };
        (
            source.clone(),
            data.editor
                .tails()
                .iter()
                .map(|t| t.name.clone())
                .collect::<Vec<String>>(),
        )
    };
    let mut edit = TailEdit::new(
        tailhawk_core::settings::Tail {
            source: of.name.clone(),
            ..Default::default()
        },
        taken,
    );
    edit.reading(of);
    if !show_tail_editor(hdlg, &mut edit) {
        return;
    }
    let Some(data) = sources_state(hdlg) else {
        return;
    };
    let data = unsafe { &mut *data };
    if !data.editor.add_tail(edit.tail) {
        set_dlg_text(
            hdlg,
            ID_S_FAULT,
            "There is no room for another tail — 512 is the limit.",
        );
        return;
    }
    sources_redraw(hdlg, data);
}

/// **Edit…** — whichever screen the chosen row calls for.
fn sources_edit_chosen(hdlg: HWND) {
    use tailhawk_core::sourceset::Chosen;
    let chosen = {
        let Some(data) = sources_state(hdlg) else {
            return;
        };
        unsafe { &*data }.editor.chosen()
    };
    match chosen {
        Chosen::Source(_) => sources_edit_source(hdlg),
        Chosen::Tail(_) => sources_edit_tail(hdlg),
        Chosen::Nothing => {}
    }
}

fn sources_edit_source(hdlg: HWND) {
    let (draft, has_secret) = {
        let Some(data) = sources_state(hdlg) else {
            return;
        };
        let data = unsafe { &*data };
        let Some(at) = (match data.editor.chosen() {
            tailhawk_core::sourceset::Chosen::Source(at) => Some(at),
            _ => None,
        }) else {
            return;
        };
        let Some(source) = data.editor.source(at) else {
            return;
        };
        (
            tailhawk_core::sourcesetup::Draft::of(source),
            data.editor.source_has_secret(at),
        )
    };
    let mut edit = SourceEdit::new(draft, has_secret);
    if !show_source_editor(hdlg, &mut edit) {
        return;
    }
    let Some(data) = sources_state(hdlg) else {
        return;
    };
    let data = unsafe { &mut *data };
    sources_took_source(hdlg, data, edit);
}

fn sources_edit_tail(hdlg: HWND) {
    let (tail, taken, reads) = {
        let Some(data) = sources_state(hdlg) else {
            return;
        };
        let data = unsafe { &*data };
        let Some(at) = (match data.editor.chosen() {
            tailhawk_core::sourceset::Chosen::Tail(at) => Some(at),
            _ => None,
        }) else {
            return;
        };
        let Some(tail) = data.editor.tail(at) else {
            return;
        };
        (
            tail.clone(),
            data.editor
                .tails()
                .iter()
                .enumerate()
                .filter(|(n, _)| *n != at)
                .map(|(_, t)| t.name.clone())
                .collect::<Vec<String>>(),
            // **The server this tail reads, so `Choose…` has somewhere to ask.** `None` for the
            // hand-edited orphan, which is why the button can be greyed rather than fail.
            data.editor
                .chosen_source()
                .and_then(|at| data.editor.source(at))
                .cloned(),
        )
    };
    let mut edit = TailEdit::new(tail, taken);
    if let Some(source) = reads {
        edit.reading(source);
    }
    if !show_tail_editor(hdlg, &mut edit) {
        return;
    }
    let Some(data) = sources_state(hdlg) else {
        return;
    };
    let data = unsafe { &mut *data };
    data.editor.replace_tail(edit.tail);
    sources_redraw(hdlg, data);
}

/// What an accepted source editor leaves behind: the source on the chosen row, and whatever the
/// reader typed into the secret box.
///
/// **A renamed source takes its credential with it**, which it did not until 2026-10-21 although
/// a comment here said so: the store is keyed on the name, and the old name went to be forgotten
/// while nothing was stored under the new one, so a reader correcting a typo lost the secret and
/// the row read `(no secret stored)` for ever. `Tailhawk/loki-tokens/nurtur-loki-live` is one of
/// those, in this machine's own store. The row's credential record now carries the original name,
/// and `Editor::secret_plan` moves both halves through `secrets::follow_rename` at Close.
fn sources_took_source(hdlg: HWND, data: &mut SourcesEdit, edit: SourceEdit) {
    let typed = edit.draft.secret.clone();
    data.editor.replace_source(edit.draft.into_source());
    if let Some(secret) = typed {
        data.editor.secret_typed(secret);
    }
    sources_redraw(hdlg, data);
}

/// Refills the tree, re-greys the verbs and re-reads the fault — the three things that follow every
/// change, in one place so none of them can be forgotten at one call site.
fn sources_redraw(hdlg: HWND, data: &mut SourcesEdit) {
    sources_quietly(|| sources_fill(hdlg, &data.editor));
    sources_verbs(hdlg, &data.editor);
    set_dlg_text(hdlg, ID_S_FAULT, data.editor.fault().unwrap_or_default());
}

unsafe extern "system" fn sources_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            let data = unsafe { &mut *(lparam.0 as *mut SourcesEdit) };
            data.editor.open();
            sources_quietly(|| sources_fill(hdlg, &data.editor));
            sources_verbs(hdlg, &data.editor);
            set_dlg_text(hdlg, ID_S_FAULT, data.editor.fault().unwrap_or_default());
            1
        }
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            if SOURCES_QUIET.with(|q| q.get()) {
                return 0;
            }
            if header.idFrom == usize::from(ID_S_TREE) {
                match header.code {
                    // **The borrow lives in this arm and nowhere else.** Taken before the match, it
                    // was still alive while `NM_DBLCLK` pumped a nested modal loop — and the tree
                    // sends focus notifications through here while that loop runs, so the procedure
                    // re-entered and took a second `&mut` to the same object. That is the aliasing
                    // `SOURCES_QUIET`'s doc comment calls the undefined behaviour, in the one path
                    // `sources_new`'s comment claims is impossible.
                    //
                    // **The row comes out of the item itself**, as the `Chosen` the fill packed
                    // into it — see `Chosen::packed`. The alternative is counting items, which is
                    // the view re-deriving the model.
                    TVN_SELCHANGEDW => {
                        let Some(data) = sources_state(hdlg) else {
                            return 0;
                        };
                        let data = unsafe { &mut *data };
                        let change = unsafe { &*(lparam.0 as *const NMTREEVIEWW) };
                        data.editor.choose(tailhawk_core::sourceset::Chosen::unpack(
                            change.itemNew.lParam.0,
                        ));
                        sources_verbs(hdlg, &data.editor);
                        return 1;
                    }
                    // **A double-click on a row is Edit.** The tree is the only thing on this
                    // dialog, so the gesture every tree in Windows has must do the obvious thing.
                    NM_DBLCLK => {
                        sources_edit_chosen(hdlg);
                        return 1;
                    }
                    _ => {}
                }
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            match (id, code) {
                (ID_S_NEW, BN_CLICKED) => {
                    sources_new(hdlg);
                    1
                }
                (ID_S_OPEN, BN_CLICKED) => {
                    sources_open(hdlg);
                    1
                }
                (ID_S_ADD_TAIL, BN_CLICKED) => {
                    sources_add_tail(hdlg);
                    1
                }
                (ID_S_EDIT, BN_CLICKED) => {
                    sources_edit_chosen(hdlg);
                    1
                }
                (ID_S_CLONE, BN_CLICKED) => {
                    let Some(data) = sources_state(hdlg) else {
                        return 0;
                    };
                    let data = unsafe { &mut *data };
                    // **A refusal says so.** A button that does nothing and says nothing is the
                    // complaint this project has made of every silent failure it has found.
                    if !data.editor.clone_chosen() {
                        set_dlg_text(
                            hdlg,
                            ID_S_FAULT,
                            "Nothing to copy — choose a row first, or there is no room for it.",
                        );
                        return 1;
                    }
                    sources_redraw(hdlg, data);
                    1
                }
                (ID_S_REMOVE, BN_CLICKED) => {
                    sources_remove(hdlg);
                    1
                }
                // **Close saves, and it has to.** Every change on this dialog is made through a
                // screen of its own that was accepted or cancelled on the spot, so by the time the
                // reader reaches Close the decisions are all behind them — a Close that threw the
                // set away would discard work they had already agreed to twice, and there is no
                // other button to press.
                (IDCANCEL, BN_CLICKED) | (IDOK, BN_CLICKED) => {
                    let Some(data) = sources_state(hdlg) else {
                        return 0;
                    };
                    let data = unsafe { &mut *data };
                    if let Some(fault) = data.editor.fault() {
                        set_dlg_text(hdlg, ID_S_FAULT, fault);
                        return 1;
                    }
                    data.editor.saved();
                    data.accepted = true;
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    1
                }
                _ => 0,
            }
        }
        // **The X is Close, gate and all.** It saved without the fault check — so the one way out
        // of a set the dialog refuses to close was also the one way to write it to the settings
        // file, including two sources sharing a name, which is the single fault this dialog exists
        // to catch.
        WM_CLOSE => {
            let Some(data) = sources_state(hdlg) else {
                return 1;
            };
            let data = unsafe { &mut *data };
            if let Some(fault) = data.editor.fault() {
                set_dlg_text(hdlg, ID_S_FAULT, fault);
                return 1;
            }
            data.editor.saved();
            data.accepted = true;
            unsafe {
                let _ = EndDialog(hdlg, 1);
            }
            1
        }
        _ => 0,
    }
}

/// **Open** — every ticked tail, or the selected one.
///
/// **It closes the dialog, because opening is leaving.** The windows appear behind it and a dialog
/// still sitting over them would have to be dismissed before they could be read; `Close` already
/// saves, so this takes the same path and names what it opened on the way out.
fn sources_open(hdlg: HWND) {
    let ticked = sources_ticked(hdlg);
    let Some(data) = sources_state(hdlg) else {
        return;
    };
    let data = unsafe { &mut *data };
    let wanted = tailhawk_core::sourceset::tails_to_open(&ticked, data.editor.chosen());
    if wanted.is_empty() {
        return;
    }
    data.open = wanted
        .iter()
        .filter_map(|at| data.editor.tail(*at).map(|t| t.name.clone()))
        .collect();
    if let Some(fault) = data.editor.fault() {
        set_dlg_text(hdlg, ID_S_FAULT, fault);
        data.open.clear();
        return;
    }
    data.editor.saved();
    data.accepted = true;
    unsafe {
        let _ = EndDialog(hdlg, 1);
    }
}

/// **Delete** — whichever row is chosen, and a source says what goes with it first.
///
/// **The count is the whole reason to ask.** Deleting a source deletes every tail that reads it, and
/// a reader who clicked Delete on a server expecting to lose one row would lose four with nothing
/// having said so. A tail is deleted without a question: it is one row, it carries no credential,
/// and Cancel on a confirmation nobody needed is worse than the undo this dialog does not have.
fn sources_remove(hdlg: HWND) {
    use tailhawk_core::sourceset::Chosen;
    let question = {
        let Some(data) = sources_state(hdlg) else {
            return;
        };
        let data = unsafe { &*data };
        match data.editor.chosen() {
            Chosen::Source(at) => {
                let Some(name) = data.editor.source(at).map(|s| s.name.clone()) else {
                    return;
                };
                Some(match data.editor.tails_of(at) {
                    0 => format!("Delete \"{name}\" and its stored secret?"),
                    1 => {
                        format!("Delete \"{name}\"? Its one tail and its stored secret go with it.")
                    }
                    many => format!(
                        "Delete \"{name}\"? Its {many} tails and its stored secret go with it."
                    ),
                })
            }
            _ => None,
        }
    };
    // **Asked with no borrow held**, because a message box pumps a modal loop and this procedure is
    // re-entered while it runs.
    if let Some(question) = question {
        if !crate::confirmed(hdlg, &question) {
            return;
        }
    }
    let Some(data) = sources_state(hdlg) else {
        return;
    };
    let data = unsafe { &mut *data };
    data.editor.remove();
    sources_redraw(hdlg, data);
}

fn sources_state(hdlg: HWND) -> Option<*mut SourcesEdit> {
    let ptr =
        unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) } as *mut SourcesEdit;
    (!ptr.is_null()).then_some(ptr)
}

/// §12.4's remote sources — the dialog the owner asked for on 2026-09-02: *"a user interface that a
/// user can paste the secret into which will store it securely."*
///
/// Reports whether the set was accepted. The caller writes `editor.sources()` into its settings and
/// takes `editor.secret_plan()` to Credential Manager.
pub fn show_sources_dialog(hwnd: HWND, data: &mut SourcesEdit) -> bool {
    // **The tree classes are asked for explicitly.** comctl32 is already loaded by the manifest and
    // the list views on the other dialogs work without this — but `SysTreeView32` is new to this
    // product, and a dialog template naming a class that is not registered creates no control at
    // all and reports nothing: an empty dialog with a working Close button.
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_TREEVIEW_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&icc);
    }
    let t = template(
        "Remote sources",
        S_DIALOG_W,
        S_DIALOG_H,
        &sources_dialog_items(),
    );
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(sources_proc),
            LPARAM(data as *mut SourcesEdit as isize),
        )
    };
    data.accepted
}

/// The one-tail editor's size, named so the template and the walk that checks it cannot disagree.
const T_DIALOG_W: i16 = 420;
const T_DIALOG_H: i16 = 104;

/// One tail's own screen — what **Add tail…** opens and what **Edit…** opens on a tail.
///
/// **It is one page, because a tail is three facts.** The owner's framing, 2026-10-21: *"They can
/// add a source, and then can create new tail with a name and choose how the source gets filtered to
/// be displayed."* Which server it reads is settled before this opens — it is whichever row the
/// reader was on — so it is stated rather than asked, and the two live fields are the name and the
/// selector.
///
/// **`Choose…` is the Nurtur half, and it is the reason the guided flow was worth building.** The
/// owner: *"the applications field is specifically a nurtur feature so I would think we need to offer
/// the user a set of fields and possible values that could be used to constrain the output based on
/// an initial fetch from the source once connected."* It asks the server what it holds and offers
/// the answer — a list of real values to tick, not a free-text box to mistype. It moved here from
/// the source editor with the split: an application is something a *view* narrows to, and asking a
/// server what it holds needs a source that is already configured enough to authenticate — which
/// on this screen it is, **except** for a tail whose source is not in the set at all. A hand-edited
/// file can produce one, and then there is no server to ask and the button is greyed.
fn tail_edit_items() -> Vec<Item> {
    let label = |text: &str, y: i16| Item::new(Class::Static, text, 0xFFFF, (7, y + 2, 58, 8), 0);
    vec![
        label("Reads:", 7),
        // **Said, not asked.** Which source a tail reads is the row the reader came from; a combo
        // box here would be a question they have already answered, and one they could answer
        // wrongly. Moving a tail between servers is Delete and Add, which is honest about what it
        // costs: the two servers have different credentials and may hold different labels.
        Item::new(Class::Static, "", ID_T_SOURCE, (69, 9, 344, 9), 0),
        label("&Name:", 23),
        Item::new(
            Class::Edit,
            "",
            ID_T_NAME,
            (69, 23, 344, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        label("S&hows:", 39),
        Item::new(
            Class::Edit,
            "",
            ID_T_QUERY,
            (69, 39, 275, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        Item::new(
            Class::Button,
            "&Choose…",
            ID_T_CHOOSE,
            (353, 38, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(Class::Static, "", ID_T_FAULT, (7, 56, 406, 18), 0),
        Item::new(
            Class::Button,
            "OK",
            IDOK,
            (293, 78, 54, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (353, 78, 60, 14),
            WS_TABSTOP,
        ),
    ]
}

/// What the one-tail editor is handed and hands back.
pub struct TailEdit {
    pub tail: tailhawk_core::settings::Tail,
    pub accepted: bool,
    /// Every **other** tail's name, so a duplicate is refused next to the box that caused it rather
    /// than discovered from the list's fault line after Close.
    taken: Vec<String>,
    /// The connection this tail reads — handed in by [`TailEdit::reading`] before the dialog opens,
    /// because `Choose…` has to ask that server what it holds and the tree knows which it is.
    ///
    /// `None` only for a tail whose source is not in the set, which a hand-edited file can produce:
    /// then `Choose…` has nowhere to send the question and is greyed rather than left to fail.
    source: Option<tailhawk_core::settings::Source>,
    /// The number of the `Choose…` this editor is waiting on, or 0. See [`next_async_token`]:
    /// an answer stamped with anything else was asked for by a dialog that has gone.
    waiting_on: usize,
}

impl TailEdit {
    pub fn new(tail: tailhawk_core::settings::Tail, taken: Vec<String>) -> Self {
        Self {
            tail,
            accepted: false,
            taken,
            source: None,
            waiting_on: 0,
        }
    }

    /// The source this tail reads, for the editor to carry to `Choose…`.
    pub fn reading(&mut self, source: tailhawk_core::settings::Source) {
        self.source = Some(source);
    }
}

/// `Choose…`'s answer, posted back from the worker that asked the server.
const WM_T_LABELS: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x0142;

/// Hands out a number to each question asked of a server, so a late answer cannot be given to the
/// wrong dialog.
///
/// **A posted message outlives the dialog that asked for it.** `Choose…` is greyed while the call
/// runs, but OK, Cancel, Esc and the X are not — dismiss the editor mid-call and the message is
/// either refused (and the box dropped correctly) or already in the thread queue. If it is queued
/// and the reader opens another tail editor straight away, USER can hand the new dialog the same
/// `HWND` value: the answer would then be reclaimed by a dialog that never asked, re-enabling its
/// `Choose…` and popping the applications picker over the **wrong tail**, writing the result into
/// it.
///
/// Not memory-unsafe — `DWLP_USER` is per-window and the new dialog set it itself, and no other
/// procedure in the crate answers this message — but it is wrong data on screen, which is worse to
/// diagnose. The asking editor stamps its number into the `WPARAM` and compares on arrival.
/// **One counter for the whole process, which is the entire point.** The guided setup's probe kept
/// its own, starting at 0 in `SourceSetup::new`, so the first probe of *every* instance of that
/// dialog was token 1 — and a token that restarts cannot tell one dialog's question from the next
/// one's, which is the hazard described above and the reason this function exists. Abandon a probe
/// mid-flight, reopen the wizard, ask again, and both answers matched. Found by review on
/// 2026-10-22.
fn next_async_token() -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

thread_local! {
    /// Suppresses the `EN_CHANGE` this dialog's own writes fire, for the reason `EDITOR_QUIET`
    /// exists one screen along: `set_dlg_text` raises it **synchronously**, so a fill that writes
    /// two boxes re-enters this procedure between them, and a handler that reads every box back
    /// into the draft would replace the very `String`s the fill is reading from.
    static TAIL_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `write`, with every notification it provokes marked as the dialog's own. Restores rather
/// than clears — see [`sources_quietly`].
fn tail_quietly<R>(write: impl FnOnce() -> R) -> R {
    let was = TAIL_QUIET.with(|q| q.replace(true));
    let out = write();
    TAIL_QUIET.with(|q| q.set(was));
    out
}

fn tail_edit_state(hdlg: HWND) -> Option<*mut TailEdit> {
    let ptr = unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) } as *mut TailEdit;
    (!ptr.is_null()).then_some(ptr)
}

/// Writes the draft into the boxes.
///
/// **The strings are owned before anything is written.** Building the write list as `&str` into the
/// draft's own `String`s and then writing them one at a time is aliasing undefined behaviour, found
/// on screen in the source editor on 2026-10-21: each write re-enters the procedure, whose
/// `EN_CHANGE` handler replaces those very `String`s, and the loop reads on into a freed buffer.
fn tail_edit_fill(hdlg: HWND, data: &TailEdit) {
    let writes: [(u16, String); 3] = [
        (ID_T_SOURCE, data.tail.source.clone()),
        (ID_T_NAME, data.tail.name.clone()),
        (ID_T_QUERY, data.tail.query.clone()),
    ];
    // **The guard is in here rather than at the call sites**, which is the shape
    // [`source_edit_fill`] settled on one screen along: a guard a caller has to remember is a guard
    // the next caller forgets, and what it is protecting is undefined behaviour rather than a
    // cosmetic flicker.
    tail_quietly(|| {
        for (id, text) in &writes {
            set_dlg_text(hdlg, *id, text);
        }
    });
}

/// Reads the boxes back into the draft. The source is not among them: it is a static.
fn tail_edit_read(hdlg: HWND, data: &mut TailEdit) {
    data.tail.name = dlg_text(hdlg, ID_T_NAME);
    data.tail.query = dlg_text(hdlg, ID_T_QUERY);
}

/// Says what is wrong with the tail as it stands, or clears the line.
fn tail_edit_say(hdlg: HWND, data: &TailEdit) {
    set_dlg_text(
        hdlg,
        ID_T_FAULT,
        tailhawk_core::sourceset::tail_being_edited(&data.tail, &data.taken).unwrap_or_default(),
    );
}

unsafe extern "system" fn tail_edit_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            let data = unsafe { &*(lparam.0 as *const TailEdit) };
            tail_edit_fill(hdlg, data);
            tail_edit_say(hdlg, data);
            // **`Choose…` needs a server to ask.** A tail whose source was not handed over — which
            // is the hand-edited orphan — has nowhere to send the question, and a button that
            // cannot work is greyed rather than left to fail.
            if let Ok(button) = unsafe { GetDlgItem(hdlg, i32::from(ID_T_CHOOSE)) } {
                let _ = unsafe { EnableWindow(button, data.source.is_some()) };
            }
            1
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            // **Every notification, not just `EN_CHANGE`, and before the state pointer is taken.**
            //
            // `set_dlg_text` is `SetDlgItemTextW`, and an edit control answers `WM_SETTEXT` by
            // sending the parent `EN_UPDATE` *and then* `EN_CHANGE` — both synchronously, so both
            // re-enter this procedure while the write that caused them still holds a reference to
            // the state. A guard that names `EN_CHANGE` alone lets `EN_UPDATE` through to take a
            // second one, which is the aliasing the quiet flag exists to prevent and not something
            // the second reference has to be *written* through to be undefined. `EnableWindow` on a
            // control that has the focus is a third route, by way of `EN_KILLFOCUS`, and a combo
            // fill is a fourth.
            //
            // **Nothing is lost by suppressing all of them**: no user gesture can be dispatched
            // inside a synchronous write, so every notification arriving while the flag is set was
            // provoked by this dialog and has nothing to tell it.
            if TAIL_QUIET.with(|q| q.get()) {
                return 1;
            }
            let Some(data) = tail_edit_state(hdlg) else {
                return 0;
            };
            let data = unsafe { &mut *data };
            match (id, code) {
                (ID_T_NAME | ID_T_QUERY, EN_CHANGE) => {
                    tail_edit_read(hdlg, data);
                    tail_edit_say(hdlg, data);
                    return 1;
                }
                (ID_T_CHOOSE, BN_CLICKED) => {
                    tail_edit_read(hdlg, data);
                    let Some(source) = data.source.clone() else {
                        return 1;
                    };
                    // Quiet, because disabling the button that was just clicked takes the focus off
                    // it and a button answers that with `BN_KILLFOCUS` — which would arrive inside
                    // this handler, where the `&mut` is live.
                    tail_quietly(|| {
                        if let Ok(button) = unsafe { GetDlgItem(hdlg, i32::from(ID_T_CHOOSE)) } {
                            let _ = unsafe { EnableWindow(button, false) };
                        }
                        set_dlg_text(
                            hdlg,
                            ID_T_FAULT,
                            "Asking this server which applications it holds…",
                        );
                    });
                    let token = next_async_token();
                    data.waiting_on = token;
                    let target = hdlg.0 as isize;
                    std::thread::spawn(move || {
                        let found =
                            crate::pull::label_values(&source, tailhawk_core::apps::APP_LABEL);
                        let hdlg = HWND(target as *mut std::ffi::c_void);
                        let boxed = Box::into_raw(Box::new(found));
                        if unsafe {
                            PostMessageW(hdlg, WM_T_LABELS, WPARAM(token), LPARAM(boxed as isize))
                        }
                        .is_err()
                        {
                            drop(unsafe { Box::from_raw(boxed) });
                        }
                    });
                    return 1;
                }
                (IDOK, BN_CLICKED) => {
                    tail_edit_read(hdlg, data);
                    if let Some(why) =
                        tailhawk_core::sourceset::tail_being_edited(&data.tail, &data.taken)
                    {
                        set_dlg_text(hdlg, ID_T_FAULT, why);
                        return 1;
                    }
                    // Trimmed on the way out, so the name the credential-free half of the
                    // model keys on is the one the reader can see.
                    data.tail.name = data.tail.name.trim().to_owned();
                    data.tail.query = data.tail.query.trim().to_owned();
                    data.accepted = true;
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    return 1;
                }
                (IDCANCEL, BN_CLICKED) => {
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    return 1;
                }
                _ => {}
            }
            0
        }
        // **The applications the server holds, offered through the picker that already exists.**
        //
        // The nested modal is opened with **nothing of this dialog borrowed** — it pumps a message
        // loop of its own, during which this procedure is re-entered, and a `&mut TailEdit` held
        // across it would be a second one taken from under the first.
        WM_T_LABELS => {
            // **Reclaimed first, whoever it turns out to be for**, or a message this dialog will
            // not act on is a leak. Then checked: see [`next_async_token`].
            let found = *unsafe {
                Box::from_raw(lparam.0 as *mut Result<Vec<String>, crate::pull::PullFault>)
            };
            let ours = tail_edit_state(hdlg)
                .is_some_and(|data| unsafe { &*data }.waiting_on == wparam.0 && wparam.0 != 0);
            if !ours {
                return 1;
            }
            if let Some(data) = tail_edit_state(hdlg) {
                unsafe { &mut *data }.waiting_on = 0;
            }
            if let Ok(button) = unsafe { GetDlgItem(hdlg, i32::from(ID_T_CHOOSE)) } {
                let _ = unsafe { EnableWindow(button, true) };
            }
            let values = match found {
                Ok(values) => values,
                Err(why) => {
                    set_dlg_text(hdlg, ID_T_FAULT, &format!("{why}"));
                    return 1;
                }
            };
            let query = {
                let Some(data) = tail_edit_state(hdlg) else {
                    return 1;
                };
                unsafe { &*data }.tail.query.clone()
            };
            let mut pick = AppsPick {
                list: tailhawk_core::apps::AppList::new(
                    &values,
                    &tailhawk_core::apps::values_in(&query, tailhawk_core::apps::APP_LABEL),
                ),
                choice: None,
            };
            let took = show_apps_dialog(hdlg, &mut pick);
            let Some(data) = tail_edit_state(hdlg) else {
                return 1;
            };
            let data = unsafe { &mut *data };
            if took || pick.choice.is_some() {
                let chosen = pick.list.chosen();
                // **Written into the selector, not into a field of its own.** `app` is one of the
                // server's labels; `values_in` reads it straight back out, so the tab still titles
                // itself `live · job-dispatcher` and Interleave still works, without a second place
                // that says the same thing.
                match tailhawk_core::apps::with_label(
                    &data.tail.query,
                    tailhawk_core::apps::APP_LABEL,
                    &chosen,
                ) {
                    Ok(query) => {
                        data.tail.query = query;
                        data.tail.apps = chosen.iter().map(|app| (*app).to_owned()).collect();
                        tail_edit_fill(hdlg, data);
                        tail_edit_say(hdlg, data);
                    }
                    Err(why) => set_dlg_text(hdlg, ID_T_FAULT, &format!("{why:?}")),
                }
            }
            1
        }
        WM_CLOSE => {
            unsafe {
                let _ = EndDialog(hdlg, 0);
            }
            1
        }
        _ => 0,
    }
}

/// Shows one tail's editor over `owner`. Reports whether it was accepted.
pub fn show_tail_editor(owner: HWND, data: &mut TailEdit) -> bool {
    let title = match data.tail.name.trim().is_empty() {
        true => "New tail",
        false => "Tail",
    };
    let t = template(title, T_DIALOG_W, T_DIALOG_H, &tail_edit_items());
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(tail_edit_proc),
            LPARAM(data as *mut TailEdit as isize),
        )
    };
    data.accepted
}

/// The guided setup's controls. **Its own range**, clear of the one-source editor's and the tail
/// editor's, because it opens over the tree exactly as they do and a stray id must not reach the
/// tree's verbs.
const ID_G_HEADING: u16 = 350;
const ID_G_COUNTER: u16 = 351;
const ID_G_FAULT: u16 = 352;
const ID_G_BACK: u16 = 353;
const ID_G_NEXT: u16 = 354;
/// Page one.
const ID_G_NAME: u16 = 355;
const ID_G_URL: u16 = 356;
/// Page two.
const ID_G_MODE: u16 = 357;
const ID_G_FOUND: u16 = 358;
/// Page three.
const ID_G_CLIENT: u16 = 359;
const ID_G_SECRET: u16 = 360;
const ID_G_SCOPE: u16 = 361;
/// Page four.
const ID_G_SUMMARY: u16 = 362;
const ID_G_ADD_TAIL: u16 = 363;
/// Labels, which are shown and hidden with the fields they belong to and so cannot all be `0xFFFF`.
const ID_G_L_NAME: u16 = 364;
const ID_G_L_URL: u16 = 365;
const ID_G_L_MODE: u16 = 366;
const ID_G_L_CLIENT: u16 = 367;
const ID_G_L_SECRET: u16 = 368;
const ID_G_L_SCOPE: u16 = 369;
/// The way out of the wizard and into the form, on every page. See
/// [`no_page_of_the_guided_setup_is_a_dead_end`].
const ID_G_MANUAL: u16 = 370;

const G_DIALOG_W: i16 = 420;
const G_DIALOG_H: i16 = 176;
/// Where a page's own controls begin, below the heading and the counter.
const G_BODY_Y: i16 = 40;

/// The guided setup — what **New source…** opens.
///
/// **One dialog, four pages, not four dialogs.** Every control exists from the start and the page
/// shows the ones it owns; a wizard built as four templates has four copies of the Back/Next row to
/// keep in step, and this program already has one dialog per *thing* rather than per *state*.
///
/// **Why a wizard at all**, in the owner's words on 2026-10-21, rejecting the form that preceded it:
/// *"I dont really understand the screen you have created, the discover button is just sitting
/// there, and all the fields next to it. that is not like the analogy I gave you of setting up email
/// where the user simply adds an email, or has an advanced option."* And then the sentence that
/// makes it a state machine rather than four fixed pages: *"the decisions about login modes would
/// modify later screens in this 'Wizard' style dialog."* [`Draft::steps`] is that — computed, so a
/// credential page that will be skipped was never one of the pages, and the counter says four when
/// four is what the reader will see.
///
/// **There is no "what should this show" page.** It was the fifth, and since the source/tail split
/// of 2026-10-21 a selector and a list of applications are what a **tail** is. The last page offers
/// a first tail instead, which is the same question asked by the screen that owns it — and a source
/// with no tails shows nothing, so the offer is the natural end of making one.
fn setup_items() -> Vec<Item> {
    let label =
        |text: &str, id: u16, y: i16| Item::new(Class::Static, text, id, (7, y + 2, 62, 9), 0);
    let field = |id: u16, y: i16, w: i16, style: u32| {
        Item::new(
            Class::Edit,
            "",
            id,
            (73, y, w, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL | style,
        )
    };
    vec![
        // The heading is the page's question — `UI-DESIGN.md`'s applications picker set that
        // pattern and the review that praised it asked for it again.
        Item::new(Class::Static, "", ID_G_HEADING, (7, 7, 340, 12), 0),
        Item::new(Class::Static, "", ID_G_COUNTER, (353, 9, 60, 9), 0),
        // Page one.
        // **`Na&me`, not `&Name`** — `&Next >` owns N on every page, and `< &Back` / `&Next >` are
        // the pair every Windows wizard uses, so it is the field that gives way.
        label("Na&me:", ID_G_L_NAME, G_BODY_Y),
        field(ID_G_NAME, G_BODY_Y, 340, 0),
        label("&Server URL:", ID_G_L_URL, G_BODY_Y + 18),
        field(ID_G_URL, G_BODY_Y + 18, 340, 0),
        // Page two.
        label("Sign in &with:", ID_G_L_MODE, G_BODY_Y),
        Item::new(
            Class::ComboBox,
            "",
            ID_G_MODE,
            (73, G_BODY_Y, 200, 80),
            WS_TABSTOP | CBS_DROPDOWNLIST | WS_VSCROLL,
        ),
        Item::new(
            Class::Static,
            "",
            ID_G_FOUND,
            (7, G_BODY_Y + 20, 406, 36),
            0,
        ),
        // Page three.
        label("C&lient id:", ID_G_L_CLIENT, G_BODY_Y),
        field(ID_G_CLIENT, G_BODY_Y, 340, 0),
        label("Secre&t:", ID_G_L_SECRET, G_BODY_Y + 18),
        field(ID_G_SECRET, G_BODY_Y + 18, 340, ES_PASSWORD),
        label("Sc&ope:", ID_G_L_SCOPE, G_BODY_Y + 36),
        field(ID_G_SCOPE, G_BODY_Y + 36, 340, 0),
        // Page four.
        Item::new(Class::Static, "", ID_G_SUMMARY, (7, G_BODY_Y, 406, 44), 0),
        Item::new(
            Class::Button,
            "&Add a tail to it now",
            ID_G_ADD_TAIL,
            (7, G_BODY_Y + 48, 200, 12),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        ),
        // The fault line and the row that walks the pages.
        Item::new(Class::Static, "", ID_G_FAULT, (7, 120, 406, 18), 0),
        // **The way out, on every page.** Chrome rather than a page's control, for the reason
        // [`no_page_of_the_guided_setup_is_a_dead_end`] gives: a page would hide it. It sits apart
        // from the three buttons that walk the wizard because it does not walk it — it leaves.
        Item::new(
            Class::Button,
            "Set it &up myself…",
            ID_G_MANUAL,
            (7, 148, 100, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "< &Back",
            ID_G_BACK,
            (213, 148, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "&Next >",
            ID_G_NEXT,
            (277, 148, 60, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (353, 148, 60, 14),
            WS_TABSTOP,
        ),
    ]
}

/// What the guided setup is handed and hands back.
pub struct SourceSetup {
    pub draft: tailhawk_core::sourcesetup::Draft,
    pub accepted: bool,
    /// Whether the reader asked for a tail to be added once the source is made.
    pub then_add_tail: bool,
    /// Which of [`Draft::steps`] is showing.
    at: usize,
    /// The probe in flight, so a late answer about an earlier URL is not written over a later one.
    asking: usize,
}

impl SourceSetup {
    pub fn new() -> Self {
        Self {
            draft: tailhawk_core::sourcesetup::Draft::default(),
            accepted: false,
            then_add_tail: true,
            at: 0,
            asking: 0,
        }
    }

    /// The page showing, clamped — `steps()` shortens when the mode changes, and the reader can be
    /// standing on a page that has just stopped existing.
    fn step(&self) -> tailhawk_core::sourcesetup::Step {
        let steps = self.draft.steps();
        steps[self.at.min(steps.len() - 1)]
    }
}

thread_local! {
    /// Suppresses the notifications this dialog's own writes fire — see `sources_quietly`, whose
    /// doc comment carries the whole argument and the undefined behaviour it is about.
    static SETUP_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn setup_quietly<R>(write: impl FnOnce() -> R) -> R {
    let was = SETUP_QUIET.with(|q| q.replace(true));
    let out = write();
    SETUP_QUIET.with(|q| q.set(was));
    out
}

fn setup_state(hdlg: HWND) -> Option<*mut SourceSetup> {
    let ptr =
        unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) } as *mut SourceSetup;
    (!ptr.is_null()).then_some(ptr)
}

/// Which controls each page owns, given the mode in force. Everything not named here is hidden
/// when that page shows.
///
/// **The mode is an argument because the secret box is the owner's own question.** He asked it of
/// the flat form on 2026-10-21 — *"I am also wondering why there is still a field for secret when we
/// dont need it"* — and the wizard inherited the fault, because this function took only the step.
/// [`Mode::SignIn`]'s own doc comment says a browser sign-in needs *"**never** a secret, which is
/// why the secret box has no business on a page this path reaches"*, and `steps()` gives that path a
/// credential page. So the page was showing it anyway. Found by review on 2026-10-22.
fn setup_page_controls(
    step: tailhawk_core::sourcesetup::Step,
    mode: tailhawk_core::sourcesetup::Mode,
) -> &'static [u16] {
    use tailhawk_core::sourcesetup::{Mode, Step};
    match step {
        Step::Server => &[ID_G_L_NAME, ID_G_NAME, ID_G_L_URL, ID_G_URL],
        Step::HowToSignIn => &[ID_G_L_MODE, ID_G_MODE, ID_G_FOUND],
        Step::Credential if mode == Mode::ClientSecret => &[
            ID_G_L_CLIENT,
            ID_G_CLIENT,
            ID_G_L_SECRET,
            ID_G_SECRET,
            ID_G_L_SCOPE,
            ID_G_SCOPE,
        ],
        Step::Credential => &[ID_G_L_CLIENT, ID_G_CLIENT, ID_G_L_SCOPE, ID_G_SCOPE],
        Step::Ready => &[ID_G_SUMMARY, ID_G_ADD_TAIL],
    }
}

/// Every control a page can own, so the ones it does not can be hidden.
const G_PAGE_ANY: [u16; 15] = [
    ID_G_L_NAME,
    ID_G_NAME,
    ID_G_L_URL,
    ID_G_URL,
    ID_G_L_MODE,
    ID_G_MODE,
    ID_G_FOUND,
    ID_G_L_CLIENT,
    ID_G_CLIENT,
    ID_G_L_SECRET,
    ID_G_SECRET,
    ID_G_L_SCOPE,
    ID_G_SCOPE,
    ID_G_SUMMARY,
    ID_G_ADD_TAIL,
];

/// Moves the focus onto the new page if the old page was holding it.
///
/// **Windows does not relocate focus when the focused window is hidden.** `Next` is the default
/// push button, so pressing Enter in the Server URL box advances the page without moving focus —
/// and the hide loop then left the focus on an invisible edit control. Keystrokes went to a box the
/// reader could not see, the mode combo could not be reached without a click, and pressing Back
/// rewrote the URL from the draft, discarding whatever had been typed into the dark. Found by
/// review on 2026-10-22.
///
/// The page's first control is the one to take it, which is why [`setup_page_controls`] returns
/// them in reading order; a page whose first control is a label falls through to the next, and a
/// page with nothing focusable leaves the focus where it is — `Next` has it by then anyway.
fn setup_focus_a_visible_control(hdlg: HWND, mine: &[u16]) {
    let focused = unsafe { GetFocus() };
    if !focused.is_invalid() && unsafe { IsWindowVisible(focused) }.as_bool() {
        return;
    }
    for id in mine {
        let Ok(c) = (unsafe { GetDlgItem(hdlg, i32::from(*id)) }) else {
            continue;
        };
        if !unsafe { IsWindowVisible(c) }.as_bool() || !unsafe { IsWindowEnabled(c) }.as_bool() {
            continue;
        }
        // A static is not somewhere the focus can usefully sit, and every page's labels are in this
        // list beside the boxes they name.
        if matches!(
            *id,
            ID_G_L_NAME
                | ID_G_L_URL
                | ID_G_L_MODE
                | ID_G_L_CLIENT
                | ID_G_L_SECRET
                | ID_G_L_SCOPE
                | ID_G_FOUND
                | ID_G_SUMMARY
        ) {
            continue;
        }
        unsafe {
            let _ = SetFocus(c);
        }
        return;
    }
}

/// Draws the page showing: its heading, its counter, its controls, and what the buttons say.
fn setup_draw(hdlg: HWND, data: &SourceSetup) {
    use tailhawk_core::sourcesetup::Step;
    let steps = data.draft.steps();
    let at = data.at.min(steps.len() - 1);
    let step = steps[at];
    let mine = setup_page_controls(step, data.draft.mode_now());

    setup_quietly(|| {
        set_dlg_text(hdlg, ID_G_HEADING, step.heading());
        set_dlg_text(
            hdlg,
            ID_G_COUNTER,
            &format!("Step {} of {}", at + 1, steps.len()),
        );
        for id in G_PAGE_ANY {
            if let Ok(c) = unsafe { GetDlgItem(hdlg, i32::from(id)) } {
                let _ =
                    unsafe { ShowWindow(c, if mine.contains(&id) { SW_SHOW } else { SW_HIDE }) };
            }
        }
        match step {
            Step::Server => {
                set_dlg_text(hdlg, ID_G_NAME, &data.draft.name);
                set_dlg_text(hdlg, ID_G_URL, &data.draft.url);
            }
            Step::HowToSignIn => {
                let names: Vec<String> = E_MODES.iter().map(|m| m.said().to_owned()).collect();
                let pick = E_MODES
                    .iter()
                    .position(|m| *m == data.draft.mode_now())
                    .unwrap_or(0);
                combo_fill(hdlg, ID_G_MODE, &names, pick);
                set_dlg_text(hdlg, ID_G_FOUND, &setup_found_said(data));
            }
            Step::Credential => {
                set_dlg_text(hdlg, ID_G_CLIENT, &data.draft.client_id);
                set_dlg_text(
                    hdlg,
                    ID_G_SECRET,
                    data.draft.secret.as_deref().unwrap_or(""),
                );
                set_dlg_text(hdlg, ID_G_SCOPE, &data.draft.scope);
            }
            Step::Ready => set_dlg_text(hdlg, ID_G_SUMMARY, &setup_summary(data)),
        }
        set_dlg_text(
            hdlg,
            ID_G_NEXT,
            if at + 1 == steps.len() {
                "&Finish"
            } else {
                "&Next >"
            },
        );
        if let Ok(c) = unsafe { GetDlgItem(hdlg, i32::from(ID_G_BACK)) } {
            let _ = unsafe { EnableWindow(c, at > 0) };
        }
        set_dlg_text(hdlg, ID_G_FAULT, "");
        setup_focus_a_visible_control(hdlg, mine);
    });
}

/// What the decision page says about the server, above the choice it is proposing.
fn setup_found_said(data: &SourceSetup) -> String {
    match (&data.draft.found, data.draft.reached) {
        // **It does not repeat what the line below already says.** `setup_said` carries the
        // finding and the reachability verdict together — *"Found ‹issuer› at ‹host›. Reached
        // it, and it wants a token"* — and this static said the first half again, word for
        // word, four lines above it. Seen on screen on 2026-10-22. What is left is the part
        // only this page can say: what was done with what was found, and whose choice it is.
        // **A document with endpoints and no `issuer` still answered.** Guarding on the issuer
        // alone sent that case to the arm below, which says nothing answered — while its endpoints
        // were sitting in the draft, filled in. The issuer is not what makes a discovery useful.
        (Some(_), _) => {
            "The endpoints that server advertises are filled in for you. Change the choice \
             above if you know better."
                .to_owned()
        }
        (_, Some(_)) => {
            "No sign-in server answered, so this is a guess — change it if you know better."
                .to_owned()
        }
        _ => "Nothing has been asked yet.".to_owned(),
    }
}

/// The last page's summary: what this source is, in the words the reader used.
fn setup_summary(data: &SourceSetup) -> String {
    let mut out = format!("{}\r\n{}", data.draft.name.trim(), data.draft.url.trim());
    out.push_str("\r\n");
    out.push_str(data.draft.mode_now().said());
    out
}

/// Reads the page showing back into the draft. Only the page showing: a hidden box holds whatever
/// it held when it was last drawn, and reading it would write a stale value over a live one.
fn setup_read(hdlg: HWND, data: &mut SourceSetup) {
    use tailhawk_core::sourcesetup::Step;
    match data.step() {
        Step::Server => {
            data.draft.name = dlg_text(hdlg, ID_G_NAME);
            // **Changing the server throws away what the last one advertised.** The wizard has no
            // endpoint boxes, so everything in the draft came from discovery about the URL that was
            // in this box when the probe ran; `point_at` is where that is decided.
            data.draft.point_at(&dlg_text(hdlg, ID_G_URL));
        }
        Step::HowToSignIn => {
            if let Some(at) = combo_selected(hdlg, ID_G_MODE, E_MODES.len()) {
                // **Chosen, not merely current.** `mode_chosen` is what stops a later probe
                // overruling the reader — see its own doc comment, which records the Loki with
                // authentication off that could never reach "No sign-in needed".
                if data.draft.mode != Some(E_MODES[at]) {
                    data.draft.mode_chosen = true;
                }
                data.draft.mode = Some(E_MODES[at]);
            }
        }
        Step::Credential => {
            data.draft.client_id = dlg_text(hdlg, ID_G_CLIENT);
            data.draft.scope = dlg_text(hdlg, ID_G_SCOPE);
            // **Typed means typed**, as in the one-source editor: until this page is read the
            // secret is `None` and the store keeps whatever it holds.
            //
            // **And a mode with no use for a secret holds none**, rather than keeping one typed
            // under another mode in plaintext for the rest of the dialog's life. The store was
            // never at risk — `Editor::secret_plan` writes only for a mode that wants one — but
            // the draft was.
            data.draft.secret = if data.draft.mode_now().needs_secret() {
                Some(dlg_text(hdlg, ID_G_SECRET))
            } else {
                None
            };
        }
        Step::Ready => {
            data.then_add_tail = unsafe {
                SendDlgItemMessageW(
                    hdlg,
                    i32::from(ID_G_ADD_TAIL),
                    BM_GETCHECK,
                    WPARAM(0),
                    LPARAM(0),
                )
            }
            .0 == 1
        }
    }
}

/// Asks the server where it signs people in, and whether the Loki itself answers — **on a worker**.
///
/// **This is what `Next` does on page one, rather than a button the reader has to find.** The form
/// this wizard replaces had a `Set up` button sitting inert beside the fields, which is the owner's
/// own complaint about it: *"the discover button is just sitting there"*. Setting up email asks you
/// to press Next, not Next and then Check.
fn setup_probe(hdlg: HWND, data: &mut SourceSetup) {
    let url = data.draft.url.trim().to_owned();
    let token = next_async_token();
    data.asking = token;
    // **Disabling the focused control is a write to it**, and `Next` is what the reader just
    // pressed, so it holds the focus — `tail_edit_proc` wraps the identical operation on `Choose…`
    // and says why. The `&mut SourceSetup` the caller holds is live across both of these.
    setup_quietly(|| {
        set_dlg_text(
            hdlg,
            ID_G_FAULT,
            "Asking this server where it signs people in, then the ones beside it…",
        );
        if let Ok(c) = unsafe { GetDlgItem(hdlg, i32::from(ID_G_NEXT)) } {
            let _ = unsafe { EnableWindow(c, false) };
        }
    });
    let target = hdlg.0 as isize;
    std::thread::spawn(move || {
        let probed = Probed {
            asked: url.clone(),
            discovery: crate::pull::discover(&url),
            reach: crate::pull::reachable(&url),
        };
        let hdlg = HWND(target as *mut std::ffi::c_void);
        let boxed = Box::into_raw(Box::new(probed));
        if unsafe { PostMessageW(hdlg, WM_G_PROBED, WPARAM(token), LPARAM(boxed as isize)) }
            .is_err()
        {
            drop(unsafe { Box::from_raw(boxed) });
        }
    });
}

/// The answer to `Next` on page one.
const WM_G_PROBED: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 0x0143;

unsafe extern "system" fn setup_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            let data = unsafe { &*(lparam.0 as *const SourceSetup) };
            setup_quietly(|| unsafe {
                SendDlgItemMessageW(
                    hdlg,
                    i32::from(ID_G_ADD_TAIL),
                    BM_SETCHECK,
                    WPARAM(usize::from(data.then_add_tail)),
                    LPARAM(0),
                );
            });
            setup_draw(hdlg, data);
            1
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            // Every notification, not just `EN_CHANGE`, and before the state pointer is taken —
            // see `tail_edit_proc`, whose comment carries the whole argument.
            if SETUP_QUIET.with(|q| q.get()) {
                return 1;
            }
            let Some(data) = setup_state(hdlg) else {
                return 0;
            };
            let data = unsafe { &mut *data };
            match (id, code) {
                (ID_G_BACK, BN_CLICKED) => {
                    setup_read(hdlg, data);
                    data.at = data.at.saturating_sub(1);
                    setup_draw(hdlg, data);
                    1
                }
                (ID_G_NEXT, BN_CLICKED) => {
                    setup_read(hdlg, data);
                    let step = data.step();
                    if let Some(why) = data.draft.blocking(step) {
                        set_dlg_text(hdlg, ID_G_FAULT, why);
                        return 1;
                    }
                    let steps = data.draft.steps();
                    let last = data.at + 1 >= steps.len();
                    if last {
                        // **Everything, not just this page.** `fault` is every page's complaint at
                        // once plus `Source::fault`'s, which is what Finish owes.
                        if let Some(why) = data.draft.fault() {
                            set_dlg_text(hdlg, ID_G_FAULT, why);
                            return 1;
                        }
                        data.accepted = true;
                        unsafe {
                            let _ = EndDialog(hdlg, 1);
                        }
                        return 1;
                    }
                    // Leaving page one is where the server gets asked, and the move happens when
                    // the answer lands.
                    if step == tailhawk_core::sourcesetup::Step::Server
                        && data.draft.found.is_none()
                    {
                        setup_probe(hdlg, data);
                        return 1;
                    }
                    data.at += 1;
                    setup_draw(hdlg, data);
                    1
                }
                // **"Set it up myself" hands the whole job to the form and leaves.**
                //
                // The owner chose this over a fourth state on page two, 2026-10-22: *"go with the
                // explicit set it up myself"*. It is the right call for the reason the dead end
                // existed at all — the endpoint boxes live in the form, and a wizard page that grew
                // its own copies of them would be two places to keep in step.
                //
                // **Finishing in the form finishes the wizard.** Walking the reader back through
                // pages they have just answered in full would be ceremony; so an accepted form
                // closes this dialog as *Finish* would, with the draft the form produced. A
                // cancelled form returns to the page they left, unchanged.
                (ID_G_MANUAL, BN_CLICKED) => {
                    setup_read(hdlg, data);
                    // **Any probe in flight is now irrelevant and must not land on top of the
                    // form's work.** Taking a fresh token is how this dialog says so: the answer
                    // arrives, fails the comparison in `WM_G_PROBED`, and is dropped.
                    data.asking = next_async_token();
                    let mut edit = SourceEdit::new(data.draft.clone(), false);
                    // **Nothing of ours is borrowed across the nested modal.** `show_source_editor`
                    // runs a message loop that can dispatch to *this* procedure, which would take a
                    // second `&mut` to the same state — so the draft is cloned out above, `data` is
                    // not touched again on this path, and the state is fetched afresh below.
                    let took = show_source_editor(hdlg, &mut edit);
                    let Some(again) = setup_state(hdlg) else {
                        return 1;
                    };
                    let again = unsafe { &mut *again };
                    if took {
                        again.draft = edit.draft;
                        unsafe {
                            let _ = EndDialog(hdlg, 1);
                        }
                    } else {
                        setup_draw(hdlg, again);
                    }
                    1
                }
                (ID_G_MODE, CBN_SELCHANGE) => {
                    setup_read(hdlg, data);
                    // The mode decides which pages remain, so the counter can change under the
                    // reader's hand — which is the point of it being computed.
                    setup_draw(hdlg, data);
                    1
                }
                (IDCANCEL, BN_CLICKED) => {
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    1
                }
                _ => 0,
            }
        }
        WM_G_PROBED => {
            let probed = unsafe { Box::from_raw(lparam.0 as *mut Probed) };
            let Some(data) = setup_state(hdlg) else {
                return 1;
            };
            let data = unsafe { &mut *data };
            setup_quietly(|| {
                if let Ok(c) = unsafe { GetDlgItem(hdlg, i32::from(ID_G_NEXT)) } {
                    let _ = unsafe { EnableWindow(c, true) };
                }
            });
            // A late answer about a URL the reader has moved on from is said, not applied — the
            // token is what tells the two apart.
            if wparam.0 != data.asking {
                return 1;
            }
            if let crate::pull::Discovery::Found { found, .. } = &probed.discovery {
                data.draft.discovered(found.clone());
            }
            data.draft.tested(reach_of(&probed.reach));
            data.at += 1;
            setup_draw(hdlg, data);
            set_dlg_text(
                hdlg,
                ID_G_FAULT,
                &crate::pull::setup_said(&probed.discovery, &probed.reach),
            );
            1
        }
        WM_CLOSE => {
            unsafe {
                let _ = EndDialog(hdlg, 0);
            }
            1
        }
        _ => 0,
    }
}

/// Shows the guided setup over `owner`. Reports whether it was finished.
pub fn show_source_setup(owner: HWND, data: &mut SourceSetup) -> bool {
    let t = template("New remote source", G_DIALOG_W, G_DIALOG_H, &setup_items());
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(setup_proc),
            LPARAM(data as *mut SourceSetup as isize),
        )
    };
    data.accepted
}

/// The one-source editor.
///
/// **Two groups and no fold.** `Advanced` used to hide every endpoint box behind one button so that
/// *"a reader who never presses it never sees an OAuth term"* — a good instinct about the wrong
/// mechanism, because the boxes it hid were the ones a reader on the manual path had come to fill
/// in. That is how the wizard's dead end stayed invisible for two days. The mode decides now
/// ([`signing_fields`]): a Loki that needs no sign-in shows no sign-in boxes, which is the same
/// kindness without the trapdoor.
///
/// **And every box explains itself**, which the owner asked for on 2026-10-22: *"the flat form can
/// be designed better than the original and should have help/tooltips explaining what each field
/// means"*. One sentence per field, from [`Field::help`], shown two ways — as a tooltip on hover and
/// on the line above the buttons as the focus moves.
const E_DIALOG_W: i16 = 420;
const E_DIALOG_H: i16 = 282;

/// *The server* — the two boxes every source has, whatever it does about signing in.
const E_G1_Y: i16 = 7;
const E_G1_H: i16 = 78;
/// *Signing in* — the mode, and then whichever boxes the mode uses.
const E_G2_Y: i16 = 89;
const E_G2_H: i16 = 129;
/// The first mode-dependent row, and the gap between rows.
///
/// **The rows are slots, not fixed positions.** `Mode::SignIn` wants a sign-in URL and no secret;
/// `Mode::ClientSecret` wants a secret and no sign-in URL. Neither set is a prefix of the other, so
/// boxes pinned to their own row would leave a hole wherever the other mode's box had been.
/// [`signing_fields`] returns them in order and the shell drops them into slots.
const E_SLOT_Y: i16 = 126;
const E_SLOT_H: i16 = 18;
/// **Five rows in the template, four ever on screen at once.**
///
/// The template is itself a valid layout — every row on its own line, nothing overlapping — because
/// a template whose controls sit on top of each other cannot be checked by reading it, and the
/// geometry test for this dialog would have to be told to ignore the very rows most likely to be
/// wrong. Runtime only ever moves a row *up* into a lower-numbered slot, so what the test proves of
/// the template holds of every mode.
const E_SLOTS: usize = 5;
/// The help line, and the row the two buttons sit on.
const E_HELP_Y: i16 = 222;
const E_BUTTONS_Y: i16 = E_DIALOG_H - 36;
/// **Checked at compile time, because both sides are constants.** The help line sat where the
/// buttons go for as long as it took to notice, and a runtime assertion about two `const`s is a
/// test that can never fail at a time when it would help.
const _: () = assert!(E_HELP_Y + 20 <= E_BUTTONS_Y);
const _: () = assert!(E_SLOT_Y + E_SLOT_H * (E_SLOTS as i16 - 1) + 12 <= E_G2_Y + E_G2_H);

/// One source's own screen — what **Edit…** opens, and what **New…** opens once the guided flow
/// has finished with it.
///
/// **Four things on the front of it, and the rest behind Advanced.** The owner, 2026-10-21, on the
/// form this replaces: *"I dont really understand the screen you have created, the discover button
/// is just sitting there, and all the fields next to it. that is not like the analogy I gave you of
/// setting up email where the user simply adds an email, or has an advanced option."* A name, where
/// the server is, what it shows, and one button that goes and works the rest out — with every OAuth
/// value still reachable for the configuration the magic cannot manage, which is the other half of
/// what he asked for.
fn source_edit_items() -> Vec<Item> {
    const BS_GROUPBOX: u32 = 0x0007;
    let group = |text: &str, id: u16, y: i16, h: i16| {
        Item::new(Class::Button, text, id, (7, y, 406, h), BS_GROUPBOX)
    };
    // Labels sit inside a group box, so they start one notch further in than they used to.
    let label =
        |text: &str, id: u16, y: i16| Item::new(Class::Static, text, id, (14, y + 2, 62, 8), 0);
    let field = |id: u16, y: i16, w: i16, style: u32| {
        Item::new(
            Class::Edit,
            "",
            id,
            (80, y, w, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL | style,
        )
    };
    use tailhawk_core::sourcesetup::Field;
    vec![
        group("The server", ID_E_SERVER_GROUP, E_G1_Y, E_G1_H),
        label(Field::Name.label(), 0xFFFF, 22),
        field(ID_E_NAME, 22, 319, 0),
        label(Field::Url.label(), 0xFFFF, 40),
        // Narrower than the rest, because Set up sits on its row: pressing it is about the URL.
        field(ID_E_URL, 40, 253, 0),
        // **One button on the front, and it is the whole analogy.** Press it and Tailhawk asks the
        // server where it signs in, asks the Loki itself whether it answers, fills in what came
        // back and says what it found in one sentence.
        //
        // **One button rather than two** — Discover and Test were separate on the form he rejected,
        // which made the reader responsible for knowing that configuring and checking are different
        // verbs. Setting up email asks you to press Next, not Next and then Check.
        Item::new(
            Class::Button,
            "Set u&p",
            ID_E_SETUP,
            (339, 39, 60, 14),
            WS_TABSTOP,
        ),
        // What Set up found, or what is still wrong. Inside the group it belongs to.
        Item::new(Class::Static, "", ID_E_FAULT, (14, 58, 385, 22), 0),
        group("Signing in", ID_E_MODE_GROUP, E_G2_Y, E_G2_H),
        label(Field::Mode.label(), 0xFFFF, 106),
        Item::new(
            Class::ComboBox,
            "",
            ID_E_MODE,
            (80, 106, 200, 80),
            WS_TABSTOP | CBS_DROPDOWNLIST | WS_VSCROLL,
        ),
        // **What the sign-in half says when there is nothing to ask.** A group box with nothing in
        // it reads as a dialog that failed to draw; a sentence reads as an answer.
        Item::new(
            Class::Static,
            "This server answers without a sign-in, so there is nothing more to set up here.",
            ID_E_NO_SIGNIN,
            (14, E_SLOT_Y, 385, 18),
            0,
        ),
        // **The mode-dependent rows, in template order rather than screen order.** Every one of
        // these is moved to its slot by `source_edit_layout` before it is shown, so where they are
        // written here matters only in that they must not be on top of anything that stays put.
        label(Field::TokenUrl.label(), ID_E_L_TOKEN, E_SLOT_Y),
        field(ID_E_TOKEN, E_SLOT_Y, 319, 0),
        label(Field::AuthUrl.label(), ID_E_L_AUTH, E_SLOT_Y + E_SLOT_H),
        field(ID_E_AUTH, E_SLOT_Y + E_SLOT_H, 319, 0),
        label(
            Field::ClientId.label(),
            ID_E_L_CLIENT,
            E_SLOT_Y + E_SLOT_H * 2,
        ),
        field(ID_E_CLIENT, E_SLOT_Y + E_SLOT_H * 2, 319, 0),
        label(
            Field::Secret.label(),
            ID_E_L_SECRET,
            E_SLOT_Y + E_SLOT_H * 3,
        ),
        field(ID_E_SECRET, E_SLOT_Y + E_SLOT_H * 3, 319, ES_PASSWORD),
        label(Field::Scope.label(), ID_E_L_SCOPE, E_SLOT_Y + E_SLOT_H * 4),
        field(ID_E_SCOPE, E_SLOT_Y + E_SLOT_H * 4, 319, 0),
        // **The help line, which is why the fields no longer have to explain themselves in their
        // labels.** It follows the focus; the same sentence is the box's tooltip.
        Item::new(Class::Static, "", ID_E_HELP, (7, E_HELP_Y, 406, 20), 0),
        Item::new(
            Class::Button,
            "OK",
            IDOK,
            (293, E_BUTTONS_Y, 54, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (353, E_BUTTONS_Y, 60, 14),
            WS_TABSTOP,
        ),
    ]
}

/// What the one-source editor is handed and hands back.
pub struct SourceEdit {
    pub draft: tailhawk_core::sourcesetup::Draft,
    pub accepted: bool,
    /// Whether this source already has a secret in the store, so the box can say so without the
    /// dialog ever being told what it is — `sourceset`'s rule, one source along.
    pub has_secret: bool,
}

impl SourceEdit {
    pub fn new(draft: tailhawk_core::sourcesetup::Draft, has_secret: bool) -> Self {
        Self {
            draft,
            accepted: false,
            has_secret,
        }
    }
}

/// The three modes, in the order the combo offers them.
const E_MODES: [tailhawk_core::sourcesetup::Mode; 3] = [
    tailhawk_core::sourcesetup::Mode::SignIn,
    tailhawk_core::sourcesetup::Mode::ClientSecret,
    tailhawk_core::sourcesetup::Mode::Open,
];

/// The label and the box that stand for one field on the source editor.
fn e_controls_of(field: tailhawk_core::sourcesetup::Field) -> (u16, u16) {
    use tailhawk_core::sourcesetup::Field;
    match field {
        Field::Name => (0xFFFF, ID_E_NAME),
        Field::Url => (0xFFFF, ID_E_URL),
        Field::Mode => (0xFFFF, ID_E_MODE),
        Field::TokenUrl => (ID_E_L_TOKEN, ID_E_TOKEN),
        Field::AuthUrl => (ID_E_L_AUTH, ID_E_AUTH),
        Field::ClientId => (ID_E_L_CLIENT, ID_E_CLIENT),
        Field::Secret => (ID_E_L_SECRET, ID_E_SECRET),
        Field::Scope => (ID_E_L_SCOPE, ID_E_SCOPE),
    }
}

/// Which field a control belongs to, for the help line that follows the focus.
fn e_field_of(id: u16) -> Option<tailhawk_core::sourcesetup::Field> {
    tailhawk_core::sourcesetup::Field::ALL
        .into_iter()
        .find(|field| e_controls_of(*field).1 == id)
}

/// Each field's help as UTF-16, built once per process.
///
/// **A tooltip keeps the pointer it is given; it does not copy the string.** So the buffer has to
/// outlive the tooltip, and a buffer built per dialog would either leak on every open or be read
/// after it was dropped. Eight strings, once, for the life of the process.
fn e_help_wide(field: tailhawk_core::sourcesetup::Field) -> *mut u16 {
    use std::sync::OnceLock;
    use tailhawk_core::sourcesetup::Field;
    static TEXTS: OnceLock<Vec<Vec<u16>>> = OnceLock::new();
    let texts = TEXTS.get_or_init(|| Field::ALL.iter().map(|f| wsz(f.help())).collect());
    let at = Field::ALL.iter().position(|f| *f == field).unwrap_or(0);
    texts[at].as_ptr().cast_mut()
}

/// Hangs a tooltip off every box, carrying the same sentence the help line shows.
///
/// **`TTF_SUBCLASS` is what makes this one call rather than a message pump.** The tooltip control
/// subclasses each box and picks the hover up itself; without it the dialog would have to relay
/// every mouse message, which is the bespoke half of a job the control already does. Asked for by
/// the owner on 2026-10-22, alongside the help line: *"should have help/tooltips explaining what
/// each field means"*.
fn source_edit_tips(hdlg: HWND) {
    use tailhawk_core::sourcesetup::Field;
    use windows::Win32::UI::Controls::{
        TOOLTIPS_CLASS, TTF_IDISHWND, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_SETMAXTIPWIDTH, TTTOOLINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WINDOW_STYLE, WS_EX_TOPMOST, WS_POPUP,
    };
    const TTS_ALWAYSTIP: u32 = 0x01;
    const TTS_NOPREFIX: u32 = 0x02;
    let tip = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST,
            TOOLTIPS_CLASS,
            windows_core::PCWSTR::null(),
            WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX),
            0,
            0,
            0,
            0,
            hdlg,
            None,
            None,
            None,
        )
    };
    let Ok(tip) = tip else { return };
    // **Without a maximum width a tooltip is one line**, however long the sentence, and runs off
    // the side of the screen. With one it wraps at that width and honours `\n` as well.
    unsafe {
        SendMessageW(tip, TTM_SETMAXTIPWIDTH, WPARAM(0), LPARAM(300));
    }
    for field in Field::ALL {
        let (_, id) = e_controls_of(field);
        let Ok(control) = (unsafe { GetDlgItem(hdlg, i32::from(id)) }) else {
            continue;
        };
        let mut info = TTTOOLINFOW {
            cbSize: std::mem::size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_SUBCLASS,
            hwnd: hdlg,
            uId: control.0 as usize,
            lpszText: windows::core::PWSTR(e_help_wide(field)),
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                tip,
                TTM_ADDTOOLW,
                WPARAM(0),
                LPARAM(&mut info as *mut TTTOOLINFOW as isize),
            );
        }
    }
}

/// Puts the mode's sign-in boxes in the slots, in order, and hides the ones it does not use.
///
/// **This is the `Advanced` fold's replacement**, and the decision half of it is
/// [`signing_fields`]: a pure list of which boxes this mode uses. All that is left here is
/// `SetWindowPos`, which is the only kind of thing the view is supposed to be doing.
fn source_edit_layout(hdlg: HWND, mode: tailhawk_core::sourcesetup::Mode) {
    use tailhawk_core::sourcesetup::{signing_fields, Field};
    let wanted = signing_fields(mode);
    editor_quietly(|| {
        for field in Field::ALL {
            let (label, box_) = e_controls_of(field);
            // Name, URL and the mode combo are on every mode's screen and never move.
            if label == 0xFFFF {
                continue;
            }
            let at = wanted.iter().position(|f| *f == field);
            for (n, id) in [label, box_].into_iter().enumerate() {
                let Ok(control) = (unsafe { GetDlgItem(hdlg, i32::from(id)) }) else {
                    continue;
                };
                let Some(slot) = at else {
                    let _ = unsafe { ShowWindow(control, SW_HIDE) };
                    continue;
                };
                // There are only so many slots, and a row placed past the last one would be drawn
                // outside the group box that is supposed to contain it.
                let slot = slot.min(E_SLOTS - 1);
                // The label sits two units below the box's top, as the template has it.
                let y = E_SLOT_Y + E_SLOT_H * slot as i16 + if n == 0 { 2 } else { 0 };
                let mut r = RECT {
                    left: 0,
                    top: i32::from(y),
                    right: 4,
                    bottom: i32::from(y) + 8,
                };
                let _ = unsafe { MapDialogRect(hdlg, &mut r) };
                let mut now = RECT::default();
                if unsafe { GetWindowRect(control, &mut now) }.is_err() {
                    continue;
                }
                let mut corner = POINT {
                    x: now.left,
                    y: now.top,
                };
                let _ = unsafe { ScreenToClient(hdlg, &mut corner) };
                let _ = unsafe {
                    SetWindowPos(
                        control,
                        None,
                        corner.x,
                        r.top,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                let _ = unsafe { ShowWindow(control, SW_SHOW) };
            }
        }
        // The sentence that stands in for the boxes when there are none.
        if let Ok(says) = unsafe { GetDlgItem(hdlg, i32::from(ID_E_NO_SIGNIN)) } {
            let _ = unsafe { ShowWindow(says, if wanted.is_empty() { SW_SHOW } else { SW_HIDE }) };
        }
    });
}

fn source_edit_state(hdlg: HWND) -> Option<*mut SourceEdit> {
    let ptr =
        unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) } as *mut SourceEdit;
    (!ptr.is_null()).then_some(ptr)
}

/// Points every box at the draft. **The secret box is never filled from the store** — this dialog
/// cannot show a secret, only replace one, which is `sourceset`'s rule in its second home.
///
/// **Owned copies, and written quietly — and the first draft of this was undefined behaviour.**
/// `set_dlg_text` raises `EN_CHANGE` synchronously, the handler for it reads every box back into
/// the draft, and the boxes below the one being written are still empty at that moment. So filling
/// the name wiped the client id, the scope and both URLs. Worse, the list of what to write held
/// `&str` **into the draft's own Strings** while the re-entry replaced them: the screen came back
/// with `A` in the sign-in URL and half the server's URL in the scope, which is what reading a
/// slice into a buffer that has been freed underneath you looks like. `sourceset`'s own
/// `SOURCES_QUIET` exists for exactly this and its doc comment says what it cost; this dialog is
/// new and had to learn it again.
fn source_edit_fill(hdlg: HWND, data: &SourceEdit) {
    let boxes: Vec<(u16, String)> = vec![
        (ID_E_NAME, data.draft.name.clone()),
        (ID_E_URL, data.draft.url.clone()),
        (ID_E_TOKEN, data.draft.token_url.clone()),
        (ID_E_AUTH, data.draft.auth_url.clone()),
        (ID_E_CLIENT, data.draft.client_id.clone()),
        (ID_E_SCOPE, data.draft.scope.clone()),
    ];
    // **The fault line and the greying are inside the quiet region too.** `source_edit_say` ends
    // with `EnableWindow` on the secret box, and disabling a control that has the keyboard focus
    // makes Windows take the focus away — whereupon the edit sends `EN_KILLFOCUS`, which is not a
    // write this dialog meant to hear about. Nesting is safe because `editor_quietly` restores.
    editor_quietly(|| {
        for (id, text) in &boxes {
            set_dlg_text(hdlg, *id, text);
        }
        source_edit_say(hdlg, data);
    });
    // **Which boxes are on screen is part of filling it in.** The mode decides, so a draft read
    // back from the settings file opens showing exactly the boxes its mode uses.
    source_edit_layout(hdlg, data.draft.mode_now());
}

thread_local! {
    /// Whether the `EN_CHANGE` now arriving is one this dialog's own writes provoked.
    ///
    /// **Checked before the state pointer is taken, not after** — the reason `SOURCES_QUIET` gives:
    /// a `&mut SourceEdit` and the pointer the re-entry reads out of `DWLP_USER` alias, and taking
    /// the second one is the undefined behaviour, not writing through it.
    static EDITOR_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `write`, with every `EN_CHANGE` it provokes marked as the dialog's own.
/// Runs `write`, with every notification it provokes marked as the dialog's own. Restores rather
/// than clears — see [`sources_quietly`].
fn editor_quietly<R>(write: impl FnOnce() -> R) -> R {
    let was = EDITOR_QUIET.with(|q| q.replace(true));
    let out = write();
    EDITOR_QUIET.with(|q| q.set(was));
    out
}

/// The fault line, and the one piece of state the secret box can honestly show.
fn source_edit_say(hdlg: HWND, data: &SourceEdit) {
    // **A renamed source keeps its secret**, since 2026-10-26: the credential record is on the
    // row and `Editor::secret_plan` moves the store's entry with the name at Close. This used to
    // say the source had none the moment the name in the box differed, which was true of the old
    // reconciliation and would now invite the reader to retype a secret that is about to follow.
    let stored = data.has_secret;
    let said = match data.draft.fault() {
        Some(why) => why.to_owned(),
        None => match (data.draft.mode_now().needs_secret(), stored) {
            // **"Stored" is as much as it may say.** Nothing here has ever seen the value.
            (true, true) => "A secret is stored for this source. Type to replace it.".to_owned(),
            (true, false) => "This source needs a secret before it can be used.".to_owned(),
            (false, _) => String::new(),
        },
    };
    set_dlg_text(hdlg, ID_E_FAULT, &said);
    // The secret is not merely hidden on the paths that do not use one — it is disabled, so the
    // reader is told rather than left to wonder why typing into it changes nothing.
    if let Ok(box_) = unsafe { GetDlgItem(hdlg, i32::from(ID_E_SECRET)) } {
        let _ = unsafe { EnableWindow(box_, data.draft.mode_now().needs_secret()) };
    }
}

/// Copies every box back into the draft.
fn source_edit_read(hdlg: HWND, data: &mut SourceEdit) {
    data.draft.name = dlg_text(hdlg, ID_E_NAME);
    data.draft.url = dlg_text(hdlg, ID_E_URL);
    data.draft.token_url = dlg_text(hdlg, ID_E_TOKEN);
    data.draft.auth_url = dlg_text(hdlg, ID_E_AUTH);
    data.draft.client_id = dlg_text(hdlg, ID_E_CLIENT);
    data.draft.scope = dlg_text(hdlg, ID_E_SCOPE);
    if let Some(at) = combo_selected(hdlg, ID_E_MODE, E_MODES.len()) {
        data.draft.mode = Some(E_MODES[at]);
    }
    // **Reading the boxes is not choosing.** This runs on every keystroke in every field, so
    // treating it as a choice would mean the reader had "chosen" the mode before they had seen it.
    // Only `CBN_SELCHANGE` is a choice — see its arm.
}

unsafe extern "system" fn source_edit_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            // **Themed, like every other dialog in this file.** Without it this one opened with
            // light system chrome on top of a dark parent — white boxes beside the list's dark
            // ones, which two screenshots showed before anybody noticed.
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            let data = unsafe { &mut *(lparam.0 as *mut SourceEdit) };
            let names: Vec<String> = E_MODES.iter().map(|m| m.said().to_owned()).collect();
            let at = E_MODES
                .iter()
                .position(|m| *m == data.draft.mode_now())
                .unwrap_or(0);
            editor_quietly(|| combo_fill(hdlg, ID_E_MODE, &names, at));
            source_edit_fill(hdlg, data);
            source_edit_tips(hdlg);
            1
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            // **Every notification, not just `EN_CHANGE`, and before the state pointer is taken.**
            //
            // `set_dlg_text` is `SetDlgItemTextW`, and an edit control answers `WM_SETTEXT` by
            // sending the parent `EN_UPDATE` *and then* `EN_CHANGE` — both synchronously, so both
            // re-enter this procedure while the write that caused them still holds a reference to
            // the state. A guard that names `EN_CHANGE` alone lets `EN_UPDATE` through to take a
            // second one, which is the aliasing the quiet flag exists to prevent and not something
            // the second reference has to be *written* through to be undefined. `EnableWindow` on a
            // control that has the focus is a third route, by way of `EN_KILLFOCUS`, and a combo
            // fill is a fourth.
            //
            // **Nothing is lost by suppressing all of them**: no user gesture can be dispatched
            // inside a synchronous write, so every notification arriving while the flag is set was
            // provoked by this dialog and has nothing to tell it.
            if EDITOR_QUIET.with(|q| q.get()) {
                return 1;
            }
            // **The help line follows the focus, and it needs no state to do it.** What a box is
            // for is a fact about the field — `Field::help` — not about this draft, so this is
            // handled before the state pointer is taken and cannot alias anything. It is the same
            // sentence the box's tooltip carries, from the same place, so the two cannot drift.
            if code == EN_SETFOCUS || code == CBN_SETFOCUS {
                if let Some(field) = e_field_of(id) {
                    editor_quietly(|| set_dlg_text(hdlg, ID_E_HELP, field.help()));
                }
                return 1;
            }
            let Some(data) = source_edit_state(hdlg) else {
                return 0;
            };
            let data = unsafe { &mut *data };
            match (id, code) {
                // **Typed means typed.** Until this fires, the secret is `None` and the store keeps
                // whatever it holds; afterwards it is what is in the box, empty included, which is
                // a reader saying this source has none.
                (ID_E_SECRET, EN_CHANGE) => {
                    data.draft.secret = Some(dlg_text(hdlg, ID_E_SECRET));
                    source_edit_say(hdlg, data);
                    return 1;
                }
                (
                    ID_E_NAME | ID_E_URL | ID_E_TOKEN | ID_E_AUTH | ID_E_CLIENT | ID_E_SCOPE,
                    EN_CHANGE,
                ) => {
                    source_edit_read(hdlg, data);
                    source_edit_say(hdlg, data);
                    return 1;
                }
                // **Offers the sign-in URL once the token URL is finished with**, and only into an
                // empty box — never over something the reader typed. `Set up` fills both when the
                // server answers; this is for the reader filling Advanced in by hand, which is the
                // case the whole advanced half exists for.
                (ID_E_TOKEN, EN_KILLFOCUS) => {
                    if data.draft.auth_url.trim().is_empty() {
                        if let Some(beside) =
                            tailhawk_core::settings::authorize_beside(&data.draft.token_url)
                        {
                            data.draft.auth_url = beside;
                            source_edit_fill(hdlg, data);
                        }
                    }
                    return 1;
                }
                (ID_E_MODE, CBN_SELCHANGE) => {
                    source_edit_read(hdlg, data);
                    // **This, and only this, is the reader choosing.** From here on `Set up` may
                    // still fill in the endpoints, but it may not overrule the choice.
                    data.draft.mode_chosen = true;
                    source_edit_say(hdlg, data);
                    // The boxes below follow the choice — which is what the mode being a fork
                    // means, and what `Advanced` could not do.
                    source_edit_layout(hdlg, data.draft.mode_now());
                    return 1;
                }
                // **Reads the boxes, then leaves the dialog alone.** The URL being asked about is
                // whatever is in front of the reader, which may have been typed a moment ago.
                (ID_E_SETUP, BN_CLICKED) => {
                    source_edit_read(hdlg, data);
                    let url = data.draft.url.trim().to_owned();
                    if url.is_empty() {
                        set_dlg_text(hdlg, ID_E_FAULT, "Type the server's URL first.");
                        return 1;
                    }
                    // Quiet, for the reason the tail editor's `Choose…` is: disabling the button
                    // that was just clicked takes the focus off it, and a button answers that with
                    // `BN_KILLFOCUS` — arriving inside this handler, where the `&mut` is live.
                    //
                    // **The sentence says where it is about to look, before it looks.** A Set up
                    // that finds nothing on the host named goes on to try `identity`, `auth`,
                    // `login`, `sso` and `idp` beside it — hostnames nobody typed — and SPEC.md
                    // §13.2's promise is that an outbound connection is never a surprise.
                    editor_quietly(|| {
                        if let Ok(button) = unsafe { GetDlgItem(hdlg, i32::from(ID_E_SETUP)) } {
                            let _ = unsafe { EnableWindow(button, false) };
                        }
                        set_dlg_text(
                            hdlg,
                            ID_E_FAULT,
                            "Asking this server where it signs people in, then the ones beside it…",
                        );
                    });
                    let target = hdlg.0 as isize;
                    std::thread::spawn(move || {
                        let probed = Probed {
                            discovery: crate::pull::discover(&url),
                            reach: crate::pull::reachable(&url),
                            asked: url,
                        };
                        let hdlg = HWND(target as *mut std::ffi::c_void);
                        let boxed = Box::into_raw(Box::new(probed));
                        if unsafe {
                            PostMessageW(hdlg, WM_S_PROBED, WPARAM(0), LPARAM(boxed as isize))
                        }
                        .is_err()
                        {
                            drop(unsafe { Box::from_raw(boxed) });
                        }
                    });
                    return 1;
                }
                (IDOK, BN_CLICKED) => {
                    source_edit_read(hdlg, data);
                    // A source that cannot be used says why and stays open, rather than being
                    // written in a state the first query would fail on.
                    if data.draft.fault().is_some() {
                        source_edit_say(hdlg, data);
                        // **No unfolding to do any more.** This used to open the advanced half on
                        // the way out, because the box being complained about could be behind it;
                        // every box the mode uses is on screen from the start now, which is the
                        // same guarantee without the special case.
                        return 1;
                    }
                    data.accepted = true;
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    return 1;
                }
                (IDCANCEL, BN_CLICKED) => {
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    return 1;
                }
                _ => {}
            }
            0
        }
        // **What the worker found, applied on the thread that owns the controls.**
        //
        // The box is taken back here and nowhere else, before anything else can return. An answer
        // about a URL the reader has since changed is still *said* — they asked for it — but it is
        // not written into boxes describing a different server.
        WM_S_PROBED => {
            let probed = unsafe { Box::from_raw(lparam.0 as *mut Probed) };
            let Some(data) = source_edit_state(hdlg) else {
                return 1;
            };
            let data = unsafe { &mut *data };
            if let Ok(button) = unsafe { GetDlgItem(hdlg, i32::from(ID_E_SETUP)) } {
                let _ = unsafe { EnableWindow(button, true) };
            }
            let still_asking = dlg_text(hdlg, ID_E_URL).trim() == probed.asked;
            if still_asking {
                if let crate::pull::Discovery::Found { found, .. } = &probed.discovery {
                    // `Draft::discovered` is what decides: it writes the endpoints, offers a scope
                    // only into an empty box, and *proposes* the login mode rather than imposing it.
                    data.draft.discovered(found.clone());
                }
                data.draft.tested(reach_of(&probed.reach));
                let at = E_MODES
                    .iter()
                    .position(|m| *m == data.draft.mode_now())
                    .unwrap_or(0);
                editor_quietly(|| unsafe {
                    SendDlgItemMessageW(
                        hdlg,
                        i32::from(ID_E_MODE),
                        CB_SETCURSEL,
                        WPARAM(at),
                        LPARAM(0),
                    );
                });
                source_edit_fill(hdlg, data);
            }
            let said = crate::pull::setup_said(&probed.discovery, &probed.reach);
            set_dlg_text(
                hdlg,
                ID_E_FAULT,
                &said_about(&said, &probed.asked, still_asking),
            );
            1
        }
        WM_CLOSE => {
            unsafe {
                let _ = EndDialog(hdlg, 0);
            }
            1
        }
        _ => 0,
    }
}

/// The core's reading of what a test reached — the shell's verdict with its Windows-transport and
/// shell-fault payloads left behind, which is all a decision can be made from.
fn reach_of(reached: &crate::pull::Reached) -> tailhawk_core::sourcesetup::Reach {
    use tailhawk_core::sourcesetup::Reach;
    match reached {
        crate::pull::Reached::WantsToken(_) => Reach::WantsToken,
        crate::pull::Reached::Answered => Reach::Answered,
        crate::pull::Reached::NothingMounted => Reach::NothingMounted,
        _ => Reach::Failed,
    }
}

/// One source's own screen. Reports whether it was accepted.
pub fn show_source_editor(parent: HWND, data: &mut SourceEdit) -> bool {
    // **`tooltips_class32` has to be asked for, and this product never had.** The tooltip is
    // created rather than declared in the template, so an unregistered class does not fail
    // visibly — `CreateWindowExW` returns an error, `source_edit_tips` returns early, and the
    // form simply has no tooltips, which is indistinguishable from not having written them.
    // Tooltips live in `ICC_BAR_CLASSES`, with the toolbars and the status bars.
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&icc);
    }
    let t = template(
        "Remote source",
        E_DIALOG_W,
        E_DIALOG_H,
        &source_edit_items(),
    );
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            parent,
            Some(source_edit_proc),
            LPARAM(data as *mut SourceEdit as isize),
        )
    };
    data.accepted
}

/// The application picker. Its own id range, above the sources dialog's.
const ID_A_LIST: u16 = 240;
const ID_A_ALL: u16 = 241;
const ID_A_NONE: u16 = 242;
const ID_A_SEPARATE: u16 = 243;
const ID_A_COUNT: u16 = 244;
const ID_A_SAVE: u16 = 245;
const ID_A_FILTER: u16 = 246;

/// A list view's checkbox state lives in the state image, not in a style bit.
const LVIS_STATEIMAGEMASK: u32 = 0xF000;
const LVM_GETITEMSTATE: u32 = LVM_FIRST + 44;
const LVM_GETITEMCOUNT: u32 = LVM_FIRST + 4;
const LVM_SETCOLUMNWIDTH: u32 = LVM_FIRST + 30;
/// Fill the remaining width. The header is measured too, so a long title is not clipped.
const LVSCW_AUTOSIZE_USEHEADER: isize = -2;
/// The state image a ticked box shows. One-based, so the second image is the tick.
const CHECKED_IMAGE: u32 = 2 << 12;
const UNCHECKED_IMAGE: u32 = 1 << 12;

/// Which way the user asked for the applications they picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// One document holding all of them, ordered by time — the owner's "interleave them".
    Interleaved,
    /// One document each — the owner's "run each in a separate log window".
    Separate,
    /// Keep this selection as a cloud entry of its own, then open it.
    ///
    /// **The owner's answer of 2026-10-02** to where entries should be made: "a button in the
    /// picker". He is already looking at the set he wants when the thought occurs.
    SaveAs,
}

/// What the picker is handed and hands back.
pub struct AppsPick {
    /// The offered applications and which are ticked. The dialog reads the ticks back into this on
    /// its way out, so a caller never asks the list view anything.
    pub list: tailhawk_core::apps::AppList,
    /// How to open them, or `None` when the dialog was cancelled.
    pub choice: Option<Pick>,
}

fn apps_dialog_items() -> Vec<Item> {
    vec![
        Item::new(
            Class::Static,
            "Which applications should this source show?",
            0xFFFF,
            (7, 7, 300, 9),
            0,
        ),
        // **The filter sits above what it filters, and filters as it is typed** — Windows' search
        // box pattern, with no Search button to press. The owner, 2026-11-27: the list is "really
        // long". The label comes first so its mnemonic lands on the box.
        Item::new(Class::Static, "&Filter:", 0xFFFF, (7, 22, 30, 8), 0),
        Item::new(
            Class::Edit,
            "",
            ID_A_FILTER,
            (40, 20, 213, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        Item::new(
            Class::Named("SysListView32"),
            "",
            ID_A_LIST,
            (7, 36, 246, 164),
            WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        ),
        Item::new(
            Class::Button,
            "&All",
            ID_A_ALL,
            (259, 36, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "&None",
            ID_A_NONE,
            (259, 54, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "Sa&ve as entry",
            ID_A_SAVE,
            (259, 72, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(Class::Static, "", ID_A_COUNT, (7, 204, 246, 9), 0),
        // **Right-aligned in one row, in the guide's order.** *Dialog Boxes*: "Right-align commit
        // buttons in a single row across the bottom of the dialog box", and the order is the
        // affirmative responses, then Cancel. They were strewn along the bottom until 2026-09-09.
        Item::new(
            Class::Button,
            "&Interleave",
            1,
            (85, 218, 78, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "&Separate windows",
            ID_A_SEPARATE,
            (167, 218, 92, 14),
            WS_TABSTOP,
        ),
        Item::new(Class::Button, "Cancel", 2, (263, 218, 56, 14), WS_TABSTOP),
    ]
}

thread_local! {
    /// Whether the ticks being changed right now are the dialog's own.
    ///
    /// **`LVM_SETITEMSTATE` raises `LVN_ITEMCHANGED` synchronously**, so filling the list re-enters
    /// `apps_proc` once per row — and the re-entry used to take a second `&mut` to the same
    /// `AppsPick` while the first was still live, which is the aliasing `FORMAT_QUIET` and
    /// `RULES_QUIET` were written for. Worse than the aliasing was what it did: the re-entry read
    /// ticks back from a list view that had only been filled as far as the current row, so every
    /// pre-ticked application below it was read as unticked and turned off. A source already
    /// narrowed to two applications opened with nothing ticked at all.
    static APPS_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };

    /// Which of the model's rows the list view holds, in its order, as the filter last left it.
    /// Row `i` of the list view is row `APPS_SHOWN[i]` of the model.
    static APPS_SHOWN: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Refills the list view with the model's rows that `filter` keeps, ticked as the model has them.
///
/// **The rows are copied out of the model first**, for the reason `WM_INITDIALOG` gives: the fill
/// re-enters `apps_proc` once per row, and must not do so while a `&mut` to the model is live.
fn apps_fill(hdlg: HWND, filter: &str) {
    let rows: Vec<(String, bool)> = {
        let Some(data) = apps_state(hdlg) else {
            return;
        };
        let data = unsafe { &*data };
        let shown = data.list.shown(filter);
        let rows = shown
            .iter()
            .map(|&at| {
                let row = &data.list.rows()[at];
                (row.name.clone(), row.chosen)
            })
            .collect();
        APPS_SHOWN.with(|s| *s.borrow_mut() = shown);
        rows
    };
    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_A_LIST)) }) else {
        return;
    };
    apps_quietly(|| unsafe {
        SendMessageW(
            list,
            windows::Win32::UI::WindowsAndMessaging::WM_SETREDRAW,
            WPARAM(0),
            LPARAM(0),
        );
        SendMessageW(list, LVM_DELETEALLITEMS, WPARAM(0), LPARAM(0));
        for (at, (name, chosen)) in rows.iter().enumerate() {
            lv_row(list, at as i32, std::slice::from_ref(name));
            lv_check(list, at as i32, *chosen);
        }
        // **Sized after every fill**, so the one column fills the list whether or not this many
        // rows need a scrollbar — Explorer's single-column views leave no dead strip either.
        SendMessageW(
            list,
            LVM_SETCOLUMNWIDTH,
            WPARAM(0),
            LPARAM(LVSCW_AUTOSIZE_USEHEADER),
        );
        SendMessageW(
            list,
            windows::Win32::UI::WindowsAndMessaging::WM_SETREDRAW,
            WPARAM(1),
            LPARAM(0),
        );
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(list, None, true);
    });
}

/// Whether the Enter that reached the default button was pressed in the filter box. **Enter there
/// moves to the list rather than opening the tail**: someone who has just typed into a search box
/// presses Enter out of habit, and that must not open whatever happened to be ticked.
fn apps_enter_in_filter(hdlg: HWND) -> bool {
    let focus = unsafe { GetFocus() };
    unsafe { GetDlgItem(hdlg, i32::from(ID_A_FILTER)) }.is_ok_and(|filter| filter == focus)
}

/// Runs `write`, with every `LVN_ITEMCHANGED` it provokes marked as the dialog's own.
fn apps_quietly<R>(write: impl FnOnce() -> R) -> R {
    APPS_QUIET.with(|q| q.set(true));
    let out = write();
    APPS_QUIET.with(|q| q.set(false));
    out
}

/// Ticks or unticks one row of a checkbox list view.
pub(crate) fn lv_check(list: HWND, at: i32, checked: bool) {
    let item = LVITEMW {
        state: LIST_VIEW_ITEM_STATE_FLAGS(if checked {
            CHECKED_IMAGE
        } else {
            UNCHECKED_IMAGE
        }),
        stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_STATEIMAGEMASK),
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            list,
            LVM_SETITEMSTATE,
            WPARAM(at as usize),
            LPARAM(&item as *const LVITEMW as isize),
        );
    }
}

/// Whether row `at` is ticked.
pub(crate) fn lv_checked(list: HWND, at: i32) -> bool {
    let state = unsafe {
        SendMessageW(
            list,
            LVM_GETITEMSTATE,
            WPARAM(at as usize),
            LPARAM(LVIS_STATEIMAGEMASK as isize),
        )
    };
    state.0 as u32 & LVIS_STATEIMAGEMASK == CHECKED_IMAGE
}

/// Reads every tick back into the model. **The list view is asked once, on the way out or when the
/// count line is redrawn** — the alternative, mirroring each click as it happens, means handling a
/// notification that also fires for selection, focus and the initial fill.
fn apps_read(hdlg: HWND, data: &mut AppsPick) {
    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_A_LIST)) }) else {
        return;
    };
    // **Only as many rows as the list view actually has.** It is filled a row at a time and each
    // row raises a notification, so this can be reached with fewer items on screen than the model
    // has; asking about a row that does not exist gets zero back, which reads as unticked, which
    // turns off a choice the user made. `apps::sync` leaves anything the ticks do not cover.
    let items = unsafe { SendMessageW(list, LVM_GETITEMCOUNT, WPARAM(0), LPARAM(0)) }.0 as usize;
    APPS_SHOWN.with(|shown| {
        let shown = shown.borrow();
        let ticks: Vec<bool> = (0..items.min(shown.len()))
            .map(|at| lv_checked(list, at as i32))
            .collect();
        tailhawk_core::apps::sync_shown(&mut data.list, &shown, &ticks);
    });
}

/// The line under the list: how many are offered, how many are ticked, and — §6 — whether the
/// server had more to offer than the list holds.
fn apps_count(hdlg: HWND, data: &AppsPick) {
    set_dlg_text(
        hdlg,
        ID_A_COUNT,
        &apps_count_text(
            data.list.rows().len(),
            (!dlg_text(hdlg, ID_A_FILTER).trim().is_empty())
                .then(|| APPS_SHOWN.with(|s| s.borrow().len())),
            data.list.chosen().len(),
            data.list.cut(),
        ),
    );
}

/// The count line's words, apart from the control it is written to.
///
/// **A function so that it can be read by a test rather than only by a person looking at the
/// dialog.** It said "1 applications, 1 chosen" for a source offering one application — the same
/// defect as the six the status bar had, in the one place a `SetDlgItemTextW` hid it from every
/// sweep that looked at status-bar text.
fn apps_count_text(offered: usize, shown: Option<usize>, chosen: usize, cut: bool) -> String {
    let shown = shown.map(|n| format!(", {n} shown")).unwrap_or_default();
    let mut text = format!(
        "{}{shown}, {chosen} chosen",
        crate::counted(offered as u64, "application")
    );
    if cut {
        text.push_str(&format!(
            " — the server offered more than {} and the rest are not listed",
            tailhawk_core::apps::MAX_APPS
        ));
    }
    text
}

const ID_C_LIST: u16 = 250;
const ID_C_UP: u16 = 251;
const ID_C_DOWN: u16 = 252;

/// What the column chooser is handed and hands back: the rows as the dialog last had them, and
/// whether the user committed. [`crate::chooser::apply`] is what turns them into a layout for a
/// local file; [`crate::chooser::remote_back`] hands a remote window's back to the core.
pub struct ColumnsPick {
    pub rows: Vec<crate::chooser::ColumnRow>,
    /// For a remote window, what each row's key is seen on — the record kinds, by the row's
    /// `column` index — drawn as a second list column. Empty for a local file, which has no
    /// kinds to speak of and keeps the one-column list.
    pub seen_on: Vec<String>,
    pub accepted: bool,
}

impl ColumnsPick {
    /// Whether the list wants its second column — see [`ColumnsPick::seen_on`].
    fn wide(&self) -> bool {
        self.seen_on.iter().any(|s| !s.is_empty())
    }
}

/// How much wider the dialog is when the list carries its *Seen on* column, in dialog units.
const COLUMNS_WIDE_BY: i16 = 150;

/// The chooser's layout — Explorer's *Choose details* is the shape being followed: a checkbox list
/// of every column, `Move up` / `Move down` beside it, and the commit row right-aligned beneath.
/// `wide` gives the list room for a second column, and moves everything to its right along.
fn columns_dialog_items(wide: bool) -> Vec<Item> {
    let extra = if wide { COLUMNS_WIDE_BY } else { 0 };
    vec![
        Item::new(
            Class::Static,
            "Select the columns to show, in the order to show them:",
            0xFFFF,
            (7, 7, 300, 9),
            0,
        ),
        Item::new(
            Class::Named("SysListView32"),
            "",
            ID_C_LIST,
            (7, 20, 220 + extra, 150),
            WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        ),
        Item::new(
            Class::Button,
            "Move &up",
            ID_C_UP,
            (233 + extra, 20, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "Move &down",
            ID_C_DOWN,
            (233 + extra, 38, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "OK",
            1,
            (177 + extra, 178, 56, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            2,
            (237 + extra, 178, 56, 14),
            WS_TABSTOP,
        ),
    ]
}

thread_local! {
    /// The chooser's own version of `APPS_QUIET` — see it for why this exists. Filling the list
    /// raises `LVN_ITEMCHANGED` once a row, synchronously, and each of those would otherwise read
    /// the ticks back out of a list that is only half filled.
    static COLUMNS_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn columns_quietly<R>(write: impl FnOnce() -> R) -> R {
    COLUMNS_QUIET.with(|q| q.set(true));
    let out = write();
    COLUMNS_QUIET.with(|q| q.set(false));
    out
}

/// Fills the list from the rows, keeping `select` selected — the row that just moved, so a person
/// clicking `Move up` twice moves one column twice rather than two columns once each.
fn columns_fill(
    hdlg: HWND,
    rows: &[crate::chooser::ColumnRow],
    seen_on: &[String],
    select: Option<usize>,
) {
    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_C_LIST)) }) else {
        return;
    };
    let wide = seen_on.iter().any(|s| !s.is_empty());
    columns_quietly(|| {
        lv_reset(list);
        lv_column(list, 0, "Column", 190);
        if wide {
            lv_column(list, 1, "Seen on", 260);
        }
        for (at, row) in rows.iter().enumerate() {
            let mut cells = vec![row.title.clone()];
            if wide {
                cells.push(seen_on.get(row.column).cloned().unwrap_or_default());
            }
            lv_row(list, at as i32, &cells);
            lv_check(list, at as i32, row.shown);
        }
        unsafe {
            SendMessageW(
                list,
                LVM_SETCOLUMNWIDTH,
                WPARAM(if wide { 1 } else { 0 }),
                LPARAM(LVSCW_AUTOSIZE_USEHEADER),
            );
        }
        if let Some(at) = select {
            lv_select(list, at);
        }
    });
}

/// Reads the ticks back, and **puts the message column's tick straight back** if it was cleared.
///
/// The tick cannot simply be refused: a list view's check boxes have no disabled state, so the way
/// to say "not this one" is to let the click happen and undo it. The row is still in the list,
/// still ticked, and the user learns the column is not optional.
fn columns_read(hdlg: HWND, data: &mut ColumnsPick) {
    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_C_LIST)) }) else {
        return;
    };
    let items = unsafe { SendMessageW(list, LVM_GETITEMCOUNT, WPARAM(0), LPARAM(0)) }.0 as usize;
    for at in 0..items.min(data.rows.len()) {
        let ticked = lv_checked(list, at as i32);
        if data.rows[at].locked {
            if !ticked {
                columns_quietly(|| lv_check(list, at as i32, true));
            }
            continue;
        }
        data.rows[at].shown = ticked;
    }
}

unsafe extern "system" fn columns_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            // Copied out before the fill, for the aliasing reason `APPS_QUIET` documents: the fill
            // re-enters this procedure once per row.
            let (rows, seen_on): (Vec<crate::chooser::ColumnRow>, Vec<String>) = {
                let data = unsafe { &*(lparam.0 as *const ColumnsPick) };
                (data.rows.clone(), data.seen_on.clone())
            };
            if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_C_LIST)) } {
                unsafe {
                    SendMessageW(
                        list,
                        LVM_SETEXTENDEDLISTVIEWSTYLE,
                        WPARAM(0),
                        LPARAM((LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT) as isize),
                    );
                }
            }
            columns_fill(hdlg, &rows, &seen_on, Some(0));
            1
        }
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            if header.idFrom == usize::from(ID_C_LIST)
                && header.code == LVN_ITEMCHANGED
                && !COLUMNS_QUIET.with(|q| q.get())
            {
                if let Some(data) = columns_state(hdlg) {
                    let data = unsafe { &mut *data };
                    columns_read(hdlg, data);
                }
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let Some(data) = columns_state(hdlg) else {
                return 0;
            };
            let data = unsafe { &mut *data };
            match id {
                ID_C_UP | ID_C_DOWN => {
                    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_C_LIST)) }) else {
                        return 1;
                    };
                    // The ticks are read first: a click on `Move up` after a tick change that this
                    // procedure has not seen would otherwise move the row and lose the tick.
                    columns_read(hdlg, data);
                    let Some(at) = lv_selected(list) else {
                        return 1;
                    };
                    if let Some(to) = crate::chooser::move_row(&mut data.rows, at, id == ID_C_UP) {
                        let rows = data.rows.clone();
                        let seen_on = data.seen_on.clone();
                        columns_fill(hdlg, &rows, &seen_on, Some(to));
                    }
                    1
                }
                1 => {
                    columns_read(hdlg, data);
                    data.accepted = true;
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    1
                }
                2 => {
                    data.accepted = false;
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    1
                }
                _ => 0,
            }
        }
        WM_CLOSE => {
            unsafe {
                let _ = EndDialog(hdlg, 0);
            }
            1
        }
        _ => 0,
    }
}

fn columns_state(hdlg: HWND) -> Option<*mut ColumnsPick> {
    let ptr =
        unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) } as *mut ColumnsPick;
    (!ptr.is_null()).then_some(ptr)
}

/// The owner's ask of 2026-09-09: *"this is a non standard way to show and hide columns … a select
/// columns dialog would be better"*. Reports whether the user committed.
pub fn show_columns_dialog(hwnd: HWND, data: &mut ColumnsPick) -> bool {
    let wide = data.wide();
    let width = 300 + if wide { COLUMNS_WIDE_BY } else { 0 };
    let t = template("Select Columns", width, 199, &columns_dialog_items(wide));
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(columns_proc),
            LPARAM(data as *mut ColumnsPick as isize),
        )
    };
    data.accepted
}

unsafe extern "system" fn apps_proc(hdlg: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_A_LIST)) } {
                unsafe {
                    SendMessageW(
                        list,
                        LVM_SETEXTENDEDLISTVIEWSTYLE,
                        WPARAM(0),
                        LPARAM((LVS_EX_CHECKBOXES | LVS_EX_FULLROWSELECT) as isize),
                    );
                }
                apps_quietly(|| {
                    lv_reset(list);
                    lv_column(list, 0, "Application", 220);
                });
            }
            apps_fill(hdlg, "");
            let data = unsafe { &mut *(lparam.0 as *mut AppsPick) };
            apps_count(hdlg, data);
            1
        }
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            if header.idFrom == usize::from(ID_A_LIST)
                && header.code == LVN_ITEMCHANGED
                && !APPS_QUIET.with(|q| q.get())
            {
                if let Some(data) = apps_state(hdlg) {
                    let data = unsafe { &mut *data };
                    apps_read(hdlg, data);
                    apps_count(hdlg, data);
                }
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == ID_A_FILTER {
                if code == EN_CHANGE {
                    apps_fill(hdlg, &dlg_text(hdlg, ID_A_FILTER));
                    if let Some(data) = apps_state(hdlg) {
                        apps_count(hdlg, unsafe { &*data });
                    }
                }
                return 0;
            }
            let Some(data) = apps_state(hdlg) else {
                return 0;
            };
            let data = unsafe { &mut *data };
            match id {
                ID_A_ALL | ID_A_NONE => {
                    let all = id == ID_A_ALL;
                    let shown = APPS_SHOWN.with(|s| s.borrow().clone());
                    if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_A_LIST)) } {
                        apps_quietly(|| {
                            for at in 0..shown.len() {
                                lv_check(list, at as i32, all);
                            }
                        });
                    }
                    data.list.choose_shown(&shown, all);
                    apps_count(hdlg, data);
                    1
                }
                1 if apps_enter_in_filter(hdlg) => {
                    if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_A_LIST)) } {
                        let _ = unsafe { SetFocus(list) };
                    }
                    1
                }
                1 | ID_A_SEPARATE | ID_A_SAVE => {
                    apps_read(hdlg, data);
                    data.choice = Some(match id {
                        1 => Pick::Interleaved,
                        ID_A_SAVE => Pick::SaveAs,
                        _ => Pick::Separate,
                    });
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    1
                }
                2 => {
                    data.choice = None;
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    1
                }
                _ => 0,
            }
        }
        WM_CLOSE => {
            unsafe {
                let _ = EndDialog(hdlg, 0);
            }
            1
        }
        _ => 0,
    }
}

fn apps_state(hdlg: HWND) -> Option<*mut AppsPick> {
    let ptr = unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) } as *mut AppsPick;
    (!ptr.is_null()).then_some(ptr)
}

/// The owner's ask of 2026-08-31: pick several applications and either interleave them or open one
/// window each.
///
/// The values come from the server immediately before this opens, so the list is what the source
/// can actually see rather than what it could see yesterday. Reports whether anything was picked;
/// `data.choice` says which way, and `data.list.chosen()` says what.
pub fn show_apps_dialog(hwnd: HWND, data: &mut AppsPick) -> bool {
    let t = template("Applications", 326, 238, &apps_dialog_items());
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(apps_proc),
            LPARAM(data as *mut AppsPick as isize),
        )
    };
    data.choice.is_some() && data.list.any()
}

/// §5's rules editor as a **modeless** dialog, laid out purely so the template walk can check it
/// without a window.
///
/// **Modeless, where Define Format and Import Layout are modal, and §5 is why.** That section asks
/// for "inline, non-modal, live preview over the real file" — the surface that replaces
/// LogExpert's "set up a dev environment and compile a DLL". A modal box covers the grid, and the
/// grid *is* the preview: every keystroke in the pattern recompiles the set and repaints the log
/// underneath. The Find dialog had already established the shape here, so this follows it rather
/// than `show_format_dialog`.
/// §7's filters, as a dialog — the Rules editor's shape, which is the point.
///
/// **It replaces the strip along the bottom.** The owner, 2026-10-06: *"the filters should be
/// defined in a dialog, which will allow editing, adding and removing filters. The little bar at
/// the bottom is confusing and hard to notice"* — and, on the Visual Studio comparison the old
/// design note leaned on, *"even if filters are a docked panel, the little line at the bottom is
/// not that. In visual studio, these are non-modal, dockable dialog boxes."* A non-modal dockable
/// editor is the eventual shape and waits on docking infrastructure this program does not have.
///
/// **Three commit buttons, and Apply is his.** *"if the filter dialog has an apply button, then it
/// is easy for the user to see the effect of the filter changes"* — so the rows behind can be
/// watched changing without first losing the dialog that changed them. The dialog is movable, so it
/// can be dragged clear of what it is filtering.
///
/// **Include and exclude are a radio pair, not two checkboxes.** §7.2 makes a chip one or the
/// other, and two independent boxes would offer a state the grammar has no meaning for. The fault
/// line below them carries whatever `ParseError` says about the expression being typed, folded to
/// the one line that fits.
///
/// **Add starts a filter as the word `new`**, which §7.2's grammar accepts and which therefore
/// always parses, and selects it so the field it lands in is the field to type into. A row that
/// could not parse would make the dialog's first act an error message.
/// One list row per filter: **Filter, Match case, Regular expression, Type**.
///
/// Pure and separate, like `rules_row_cells`, because what it decides is a requirement rather than
/// a drawing detail. §7.1 keeps a disabled filter's place *and its text* rather than dropping it —
/// which is the row's check box, and why "off" cannot be an absence — and the two middle columns
/// are [`phrase_of`](tailhawk_core::filter::phrase_of)'s reading of the filter's own text, so what
/// the list says about a row is what the boxes above it say when that row is selected.
///
/// **An em dash, not `No`, for an expression that is not a phrase.** `level >= Warning` is neither
/// a regular expression nor case-sensitive-or-not; answering `No` twice would be two small
/// untruths, and the dash says the question does not arise.
pub fn filter_row_cells(editor: &tailhawk_core::filter::Editor) -> Vec<[String; 4]> {
    editor
        .rows()
        .iter()
        .map(|chip| {
            let phrase = tailhawk_core::filter::phrase_of(&chip.source);
            let yes_no = |yes: bool| {
                if phrase.structured {
                    "—"
                } else if yes {
                    "Yes"
                } else {
                    "No"
                }
                .to_owned()
            };
            [
                chip.source.clone(),
                yes_no(phrase.match_case),
                yes_no(phrase.regex),
                match chip.polarity {
                    tailhawk_core::filter::Polarity::Include => "Include",
                    tailhawk_core::filter::Polarity::Exclude => "Exclude",
                }
                .to_owned(),
            ]
        })
        .collect()
}

/// The dialog, laid out as the owner asked for it on 2026-10-16: the phrase and what it is across
/// the top, the filters themselves filling the middle, the verbs on them down the right, and the
/// four bulk acts under the list.
///
/// **Modelled on Hoo WinTail's *Set Include & Exclude Filters*, from a screenshot he supplied** —
/// `CLEANROOM.md` §3 allows that product as observable behaviour, which a screenshot of its running
/// window is. What is taken is the arrangement: a phrase box with the per-filter options beside it,
/// one list carrying every filter with a check box for its enabled mark, the acts as buttons down
/// the right rather than hidden in a context menu, and Enable/Disable all. What is **not** taken is
/// its model — our filters are §7.2 expressions, not phrases with flags, so `Edit…` keeps the
/// column-aware composer and the two option boxes are readings of the expression rather than state
/// stored beside it. Import and Export are left out: this program has no filter file to import.
fn filters_dialog_items() -> Vec<Item> {
    const BS_AUTORADIOBUTTON: u32 = 0x0009;
    const WS_GROUP: u32 = 0x0002_0000;
    let verb = |text: &str, id: u16, y: i16| {
        Item::new(
            Class::Button,
            text,
            id,
            (V_VERB_X, y, V_VERB_W, 14),
            WS_TABSTOP,
        )
    };
    // The option row starts at the left edge rather than under the phrase box: "Regular
    // expression" and a radio pair do not fit in what is left beside a label.
    let option = |text: &str, id: u16, x: i16, w: i16| {
        Item::new(
            Class::Button,
            text,
            id,
            (x, 25, w, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        )
    };
    let bulk = |text: &str, id: u16, x: i16, y: i16| {
        Item::new(Class::Button, text, id, (x, y, V_BULK_W, 14), WS_TABSTOP)
    };
    // A heading over a group of buttons: a static, so the dialog's own ink colours it.
    let heading =
        |text: &str, x: i16, y: i16| Item::new(Class::Static, text, 0xFFFF, (x, y, 100, 8), 0);
    vec![
        Item::new(
            Class::Static,
            "Filter p&hrase:",
            0xFFFF,
            (V_LEFT, 9, 52, 8),
            0,
        ),
        Item::new(
            Class::Edit,
            "",
            ID_V_TEXT,
            (V_FIELD_X, 7, V_LEFT + V_LIST_W - V_FIELD_X - 16, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        // **The expression builder, at the end of the expression it edits.** The phrase box
        // holds the expression as text, which is enough to change a word and no help at all in
        // writing `level >= Warning` against a column whose spelling differs from its heading;
        // the door to the builder used to be the last button of the right-hand column, which the
        // owner found "not associated with the small edit box". A `…` beside a field is how
        // Windows says a chooser opens for it.
        Item::new(
            Class::Button,
            "…",
            ID_V_EDIT,
            (V_LEFT + V_LIST_W - 14, 7, 14, 12),
            WS_TABSTOP,
        ),
        option("E&nable", ID_V_ENABLED, V_LEFT, 35),
        option("&Match case", ID_V_CASE, 48, 51),
        option("Re&gular expression", ID_V_REGEX, 105, 83),
        Item::new(
            Class::Button,
            "&Include",
            ID_V_INCLUDE,
            (194, 25, 39, 10),
            WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON,
        ),
        Item::new(
            Class::Button,
            "E&xclude",
            ID_V_EXCLUDE,
            (239, 25, 39, 10),
            BS_AUTORADIOBUTTON,
        ),
        Item::new(
            Class::Named("SysListView32"),
            "",
            ID_V_LIST,
            (V_LEFT, 42, V_LIST_W, 126),
            WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        ),
        // **Two groups, each under a heading that names what its buttons act on** — the owner,
        // 2026-10-28: "some buttons operate on the list, and some on the selected filter; it
        // should be obvious what each button is associated with." The selected filter's verbs
        // stand in the right-hand column beside the row they act on; the whole list's stand
        // under the list, New and Remove all with the four that turn a polarity on or off.
        heading("All filters", V_LEFT, 172),
        bulk("Ne&w", ID_V_ADD, V_LEFT, 182),
        bulk("Remove &all", ID_V_REMOVE_ALL, 159, 182),
        bulk("Ena&ble all include", ID_V_ON_INCLUDE, V_LEFT, 199),
        bulk("Enabl&e all exclude", ID_V_ON_EXCLUDE, 159, 199),
        bulk("Disab&le all include", ID_V_OFF_INCLUDE, V_LEFT, 216),
        bulk("Disable all ex&clude", ID_V_OFF_EXCLUDE, 159, 216),
        // **The rule the include filters combine under, as one choice for the whole list** —
        // the owner, 2026-10-29: "currently they are all anded together, it would be good to be
        // able to select either and or or." Explorer's search and Outlook's rules put it the
        // same way; the excludes subtract under either.
        Item::new(
            Class::Static,
            "Rows must match:",
            0xFFFF,
            (V_LEFT, 237, 64, 8),
            0,
        ),
        Item::new(
            Class::Button,
            "all include fil&ters",
            ID_V_ALL,
            (73, 235, 84, 10),
            WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON,
        ),
        Item::new(
            Class::Button,
            "an&y include filter",
            ID_V_ANY,
            (165, 235, 84, 10),
            BS_AUTORADIOBUTTON,
        ),
        Item::new(
            Class::Static,
            "",
            ID_V_FAULT,
            (V_LEFT, 253, V_LIST_W, 16),
            WS_GROUP,
        ),
        Item::new(
            Class::Button,
            "OK",
            IDOK,
            (V_VERB_X, 7, V_VERB_W, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (V_VERB_X, 24, V_VERB_W, 14),
            WS_TABSTOP,
        ),
        verb("A&pply", ID_V_APPLY, 41),
        heading("Selected filter", V_VERB_X, 66),
        verb("&Remove", ID_V_REMOVE, 76),
        verb("&Up", ID_V_UP, 93),
        verb("&Down", ID_V_DOWN, 110),
    ]
}

fn rules_dialog_items() -> Vec<Item> {
    let label = |text: &str, y: i16, w: i16| {
        Item::new(Class::Static, text, 0xFFFF, (R_LEFT, y + 2, w, 8), 0)
    };
    let verb = |text: &str, id: u16, row: i16| {
        Item::new(
            Class::Button,
            text,
            id,
            (R_VERB_X, R_TOP + row * 17, R_VERB_W, 14),
            WS_TABSTOP,
        )
    };
    let field = |id: u16, y: i16, x: i16, w: i16| {
        Item::new(
            Class::Edit,
            "",
            id,
            (x, y, w, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        )
    };
    let check = |text: &str, id: u16, x: i16, w: i16| {
        Item::new(
            Class::Button,
            text,
            id,
            (x, R_TOP + 163, w, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        )
    };
    let small = |text: &str, id: u16, x: i16, w: i16| {
        Item::new(Class::Button, text, id, (x, 6, w, 14), WS_TABSTOP)
    };
    vec![
        // **The set in front, across the top**: which set these rules are, what it is called,
        // and what it applies to — `UI-DESIGN.md` §5's `Apply to ▾`, beside the switcher §2.1
        // reserves a chip for.
        label("&Set:", 7, 18),
        Item::new(
            Class::ComboBox,
            "",
            ID_R_SET,
            (26, 6, 100, 90),
            WS_TABSTOP | CBS_DROPDOWNLIST | WS_VSCROLL,
        ),
        Item::new(Class::Static, "Na&me:", 0xFFFF, (131, 9, 24, 8), 0),
        field(ID_R_SETNAME, 7, 157, 72),
        small("New set", ID_R_NEWSET, 234, 42),
        small("Delete set", ID_R_DELSET, 280, 46),
        small("Appl&y to ▾", ID_R_APPLYTO, 330, 83),
        Item::new(
            Class::Named("SysListView32"),
            "",
            ID_R_LIST,
            (R_LEFT, R_TOP, R_LIST_W, 100),
            WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        ),
        verb("&Add", ID_R_ADD, 0),
        verb("&Remove", ID_R_REMOVE, 1),
        verb("Move &up", ID_R_UP, 2),
        verb("Move &down", ID_R_DOWN, 3),
        verb("Move t&o set ▾", ID_R_MOVETO, 4),
        label("&Name:", R_TOP + 107, 44),
        field(ID_R_NAME, R_TOP + 107, R_FIELD_X, 252),
        Item::new(
            Class::Static,
            "&Pattern:",
            ID_R_PATLABEL,
            (R_LEFT, R_TOP + 125, 44, 8),
            0,
        ),
        field(ID_R_PATTERN, R_TOP + 123, R_FIELD_X, 252),
        Item::new(
            Class::Button,
            "Te&xt…",
            ID_R_FGPICK,
            (R_LEFT, R_TOP + 140, 50, 14),
            WS_TABSTOP,
        ),
        // A bordered box the colour is painted into, not a field spelling it out.
        Item::new(
            Class::Static,
            "",
            ID_R_FG,
            (60, R_TOP + 140, 55, 14),
            WS_BORDER,
        ),
        Item::new(
            Class::Button,
            "Bac&kground…",
            ID_R_BGPICK,
            (125, R_TOP + 140, 70, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Static,
            "",
            ID_R_BG,
            (200, R_TOP + 140, 55, 14),
            WS_BORDER,
        ),
        check("&Enabled", ID_R_ENABLED, R_LEFT, 50),
        check("&Whole line", ID_R_WHOLE, 62, 56),
        check("&Ignore case", ID_R_CASE, 122, 60),
        check("&Literal", ID_R_LITERAL, 186, 44),
        check("W&here (tests the record)", ID_R_WHERE, 234, 110),
        Item::new(
            Class::Static,
            "",
            ID_R_ERROR,
            (R_LEFT, R_TOP + 179, 400, 16),
            0,
        ),
        Item::new(
            Class::Button,
            "OK",
            ID_R_SAVE,
            (303, R_TOP + 204, 50, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (357, R_TOP + 204, 56, 14),
            WS_TABSTOP,
        ),
    ]
}

/// The rules dialog's own state: the window it previews over, and the custom colours the two
/// pickers share for as long as it is up.
struct RulesState {
    owner: HWND,
    custom: [COLORREF; 16],
    /// The two swatches' brushes, so the colour a rule uses is **shown** rather than spelled.
    ///
    /// **The owner's report of 2026-10-02**: *"after selecting a colur, that colour should be
    /// showing, not its rgb value"*. The fields beside the pick buttons held `#ff0000`, which is
    /// the one thing a reader choosing a colour does not need to read — and the list column beside
    /// them had been showing a sample since `UX-REVIEW` 14, so the dialog disagreed with itself.
    ///
    /// Held here and freed on destroy, because a brush handed to `WM_CTLCOLORSTATIC` has to outlive
    /// the message.
    swatch: [Option<windows::Win32::Graphics::Gdi::HBRUSH>; 2],
}

thread_local! {
    /// Suppresses the `EN_CHANGE` a programmatic `SetDlgItemTextW` fires, for the reason
    /// `FORMAT_QUIET` does — an edit control cannot tell a typist from a caller, and refreshing
    /// the fields on a selection change would otherwise write those fields straight back into the
    /// model, marking a set dirty for having been looked at.
    ///
    /// A `thread_local` rather than a field of [`RulesState`] for the same reason as well: a
    /// `&mut RulesState` and the pointer the reader takes out of `DWLP_USER` alias, and the
    /// optimiser is entitled to drop a store it can prove nobody reads through that reference.
    static RULES_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn rules_quietly<R>(write: impl FnOnce() -> R) -> R {
    RULES_QUIET.with(|q| q.set(true));
    let out = write();
    RULES_QUIET.with(|q| q.set(false));
    out
}

fn rules_state(hdlg: HWND) -> Option<&'static mut RulesState> {
    let at = unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) };
    (at != 0).then(|| unsafe { &mut *(at as *mut RulesState) })
}

/// §5's rules editor, created **modeless** so the grid it previews over stays on screen.
///
/// The editor itself lives on the shell, not in here: the dialog reads and writes it through
/// [`crate::rules_read`] and [`crate::rules_apply`], and the second of those repaints the log
/// under the box on every change. That is §5's "live preview over the real file".
///
/// **Modal since 2026-09-09, and the preview survives it.** The owner: *"regarding the rules editor
/// not being modal, the background window should still get redrawn when a change is made, it
/// doesnt need it to be modeless to have a live preview"* — which is right: a modal dialog runs a
/// message loop that dispatches the owner's `WM_PAINT` like any other, so the log still recolours
/// under it as a pattern is typed. What modeless bought was scrolling the log while the box was
/// open, and what it cost was a dialog that could be sent behind its owner and closed from the
/// menu bar. Returns when the box has gone.
/// Shows §7's filters dialog, modal over `owner`.
///
/// **Modal, with an Apply, rather than modeless.** The eventual shape is a non-modal dockable
/// editor and it waits on docking infrastructure this program does not have — the owner's decision,
/// 2026-10-06. Apply is what makes modal bearable meanwhile: a change can be seen without the
/// dialog going away, and the dialog can be dragged off the rows it is filtering.
pub fn show_filters_dialog(owner: HWND) {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LISTVIEW_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&icc);
    }
    let t = template("Filters", V_DIALOG_W, V_DIALOG_H, &filters_dialog_items());
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(filters_proc),
            LPARAM(owner.0 as isize),
        );
    }
}

unsafe extern "system" fn filters_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_V_LIST)) } {
                unsafe {
                    SendMessageW(
                        list,
                        LVM_SETEXTENDEDLISTVIEWSTYLE,
                        WPARAM(0),
                        LPARAM((LVS_EX_FULLROWSELECT | LVS_EX_CHECKBOXES) as isize),
                    );
                }
            }
            // **Only the row the model selected is highlighted.** Opened to manage, that is row 0
            // of a non-empty list; opened to add, nothing — and a list highlighting row 0 beside
            // an empty field for a row not yet made would have the screen and the model disagree
            // from the first glance.
            let at = crate::filters_read(|editor| editor.selected()).flatten();
            filters_refresh(hdlg, at);
            // **A dialog opened to add exists so a filter can be typed.** `Ctrl+L` is one gesture,
            // and it stays one only if the caret is already in the field: empty, for the row the
            // first keystroke makes, or holding a button's offered row, selected whole so the
            // first thing typed lands over the placeholder rather than beside it. Returning 0 is
            // how a dialog says it set the focus itself; the dialog manager would otherwise put it
            // on the list.
            if crate::filters_read(|editor| {
                editor.offered().is_some() || editor.pending().is_some()
            })
            .unwrap_or(false)
            {
                if let Ok(field) = unsafe { GetDlgItem(hdlg, i32::from(ID_V_TEXT)) } {
                    unsafe {
                        let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(field);
                        SendMessageW(field, EM_SETSEL, WPARAM(0), LPARAM(-1));
                    }
                }
                return 0;
            }
            1
        }
        // Painting is answered before the quiet guard, as the rules editor's is and for the same
        // reason: the guard exists to ignore selections the dialog made itself, and a repaint is
        // not a selection. Suppressing it would leave the rows undimmed for as long as the list
        // was being rebuilt — which is every keystroke.
        WM_NOTIFY
            if unsafe { &*(lparam.0 as *const NMHDR) }.idFrom == usize::from(ID_V_LIST)
                && unsafe { &*(lparam.0 as *const NMHDR) }.code == NM_CUSTOMDRAW =>
        {
            let answer = filters_custom_draw(lparam);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_MSGRESULT), answer);
            }
            1
        }
        WM_NOTIFY if FILTERS_QUIET.with(|q| q.get()) => {
            // `lv_select` raises `LVN_ITEMCHANGED` synchronously from inside the refill, and that
            // re-entry would read the text box before the refill has written it.
            0
        }
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            if header.idFrom == usize::from(ID_V_LIST) && header.code == LVN_ITEMCHANGED {
                if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_V_LIST)) } {
                    // **The check boxes are read first and unconditionally, not in an `else`.**
                    // One `LVN_ITEMCHANGED` can carry both a new selection and a new check state —
                    // clicking the box of a row that is not the selected one is exactly that — and
                    // treating the two as alternatives dropped the tick. Nothing on screen said so
                    // either: the next refill writes every box back from the model, so the tick
                    // appeared to take and then reverted a keystroke later.
                    //
                    // The control reports *that* a state changed and not which way, so every row's
                    // box is handed to the model, which ignores the ones that already agree — and
                    // so leaves an offered row an offer. Working out which box moved is the
                    // reading that can come out the wrong way round.
                    let rows = crate::filters_read(|e| e.rows().len()).unwrap_or(0);
                    // Bounded by what the list actually holds, as the apps picker's own read is:
                    // `lv_checked` answers `false` for a row the control does not have, and false
                    // means *turn that filter off*.
                    let shown =
                        unsafe { SendMessageW(list, LVM_GETITEMCOUNT, WPARAM(0), LPARAM(0)) }.0
                            as usize;
                    let shown = shown.min(rows);
                    let checks: Vec<bool> =
                        (0..shown).map(|i| lv_checked(list, i as i32)).collect();
                    let changed = crate::filters_write(|editor| {
                        let before: Vec<bool> = editor
                            .rows()
                            .iter()
                            .take(shown)
                            .map(|c| c.enabled)
                            .collect();
                        for (i, on) in checks.iter().enumerate() {
                            editor.set_enabled(i, *on);
                        }
                        before != checks
                    })
                    .unwrap_or(false);
                    let at = lv_selected(list);
                    let was = crate::filters_read(|e| e.selected()).flatten();
                    if at != was {
                        filters_take_field(hdlg);
                        crate::filters_write(|editor| editor.select(at));
                        filters_show_selected(hdlg);
                    } else if changed {
                        filters_show_selected(hdlg);
                        unsafe {
                            let _ =
                                windows::Win32::Graphics::Gdi::InvalidateRect(list, None, false);
                        }
                    }
                }
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let owner = HWND(
                unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) }
                    as *mut core::ffi::c_void,
            );
            // **Checked before anything reads the editor**, the lesson `SOURCES_QUIET` records:
            // the re-entry must turn back before it can take a second look at state the write is
            // in the middle of.
            if code == EN_CHANGE && FILTERS_QUIET.with(|q| q.get()) {
                return 1;
            }
            match (id, code) {
                (ID_V_TEXT, EN_CHANGE) => {
                    let before = crate::filters_read(|e| e.rows().len()).unwrap_or(0);
                    filters_take_field(hdlg);
                    let after = crate::filters_read(|e| e.rows().len()).unwrap_or(0);
                    // **The first keystroke of a dialog opened to add makes the row**, and a row
                    // that did not exist a moment ago has to be listed and selected: the one
                    // refresh that writes the text box back, which this keystroke can afford.
                    // Writing the text puts the caret at the start; select-all then collapse
                    // puts it back at the end, because a collapse lands on the selection's
                    // active end and `EM_SETSEL` with a start of -1 alone only collapses.
                    if after > before {
                        let at = crate::filters_read(|e| e.selected()).flatten();
                        filters_refresh(hdlg, at);
                        if let Ok(field) = unsafe { GetDlgItem(hdlg, i32::from(ID_V_TEXT)) } {
                            unsafe {
                                let _ =
                                    windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(field);
                                SendMessageW(field, EM_SETSEL, WPARAM(0), LPARAM(-1));
                                SendMessageW(field, EM_SETSEL, WPARAM(usize::MAX), LPARAM(0));
                            }
                        }
                        return 1;
                    }
                    // **The row and the two option boxes keep up, and the text box is not
                    // touched.** `/err/i` typed into the phrase box is a regular expression from
                    // the moment it parses, and the row and the boxes should say so — but a full
                    // refresh writes this very control and would throw the caret to the end on
                    // every keystroke, and rebuilding the list would reset its scroll besides.
                    // One row's cells, which is all that can have changed.
                    filters_quietly(|| {
                        filters_fill_row(hdlg);
                        filters_fill_options(hdlg);
                    });
                    1
                }
                (ID_V_INCLUDE | ID_V_EXCLUDE, _) => {
                    filters_take_field(hdlg);
                    // **With no row selected the pair has only turned the pending polarity**, and
                    // a refresh would write an empty text over whatever was half-typed.
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    if at.is_some() {
                        filters_refresh(hdlg, at);
                    }
                    1
                }
                (ID_V_ENABLED, _) => {
                    let on = unsafe {
                        SendDlgItemMessageW(
                            hdlg,
                            i32::from(ID_V_ENABLED),
                            BM_GETCHECK,
                            WPARAM(0),
                            LPARAM(0),
                        )
                        .0 == 1
                    };
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    if let Some(at) = at {
                        crate::filters_write(|editor| editor.set_enabled(at, on));
                    }
                    filters_refresh(hdlg, at);
                    1
                }
                (ID_V_CASE | ID_V_REGEX, _) => {
                    if filters_take_option(hdlg) {
                        let at = crate::filters_read(|e| e.selected()).flatten();
                        filters_refresh(hdlg, at);
                    } else {
                        // The phrase box is mid-edit and does not parse. The box the reader just
                        // clicked goes back to what the filter still says, and what they were
                        // typing is left where it is.
                        filters_quietly(|| filters_fill_options(hdlg));
                    }
                    1
                }
                (ID_V_UP | ID_V_DOWN, _) => {
                    filters_take_field(hdlg);
                    crate::filters_write(|editor| editor.move_selected(id == ID_V_DOWN));
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    filters_refresh(hdlg, at);
                    1
                }
                (ID_V_REMOVE_ALL, _) => {
                    crate::filters_write(|editor| editor.remove_all());
                    set_dlg_text(hdlg, ID_V_FAULT, "");
                    filters_refresh(hdlg, None);
                    1
                }
                (ID_V_ALL | ID_V_ANY, _) => {
                    filters_take_field(hdlg);
                    let combine = if id == ID_V_ANY {
                        tailhawk_core::filter::Combine::Any
                    } else {
                        tailhawk_core::filter::Combine::All
                    };
                    crate::filters_write(|editor| editor.set_combine(combine));
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    filters_refresh(hdlg, at);
                    1
                }
                (ID_V_ON_INCLUDE | ID_V_ON_EXCLUDE | ID_V_OFF_INCLUDE | ID_V_OFF_EXCLUDE, _) => {
                    filters_take_field(hdlg);
                    let polarity = if id == ID_V_ON_INCLUDE || id == ID_V_OFF_INCLUDE {
                        tailhawk_core::filter::Polarity::Include
                    } else {
                        tailhawk_core::filter::Polarity::Exclude
                    };
                    let on = id == ID_V_ON_INCLUDE || id == ID_V_ON_EXCLUDE;
                    crate::filters_write(|editor| editor.set_all(polarity, on));
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    filters_refresh(hdlg, at);
                    1
                }
                (ID_V_ADD, _) => {
                    // **The same offer `Filter: include` arrives with**, so a row that appeared
                    // because a button was pressed and a row that appeared because the dialog was
                    // opened to add behave identically: both wait to be typed into, and neither
                    // becomes a filter until something is.
                    filters_take_field(hdlg);
                    crate::filters_write(|editor| {
                        // The row the pending polarity was waiting to make, or an include.
                        let polarity = editor
                            .pending()
                            .unwrap_or(tailhawk_core::filter::Polarity::Include);
                        editor.offer(polarity)
                    });
                    set_dlg_text(hdlg, ID_V_FAULT, "");
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    filters_refresh(hdlg, at);
                    if let Ok(field) = unsafe { GetDlgItem(hdlg, i32::from(ID_V_TEXT)) } {
                        unsafe {
                            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(field);
                        }
                    }
                    1
                }
                (ID_V_REMOVE, _) => {
                    crate::filters_write(|editor| editor.remove());
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    filters_refresh(hdlg, at);
                    1
                }
                (ID_V_EDIT, _) => {
                    filters_take_field(hdlg);
                    let seed = crate::filters_read(|editor| {
                        editor
                            .selected()
                            .and_then(|at| editor.rows().get(at))
                            .map(|chip| {
                                (
                                    chip.source.clone(),
                                    chip.polarity == tailhawk_core::filter::Polarity::Include,
                                )
                            })
                    })
                    .flatten();
                    // Read out and the borrow dropped before the nested dialog, which pumps its
                    // own loop — a `STATE` borrow held across that is the `RefCell` panic.
                    if let Some((expression, include)) = seed {
                        let mut edit = FilterEdit {
                            columns: crate::filters_columns(),
                            include,
                            scope: None,
                            expression,
                            manual: true,
                            accepted: false,
                        };
                        if show_filter_dialog(hdlg, &mut edit) {
                            let polarity = if edit.include {
                                tailhawk_core::filter::Polarity::Include
                            } else {
                                tailhawk_core::filter::Polarity::Exclude
                            };
                            // **The text first.** A text that will not parse leaves the row exactly
                            // as it was, and the polarity is part of "as it was" — changing it
                            // anyway would half-apply an edit the dialog had just refused.
                            let fault = crate::filters_write(|editor| {
                                match editor.retext(&edit.expression) {
                                    Ok(()) => {
                                        editor.set_polarity(polarity);
                                        String::new()
                                    }
                                    Err(e) => one_line(&e.to_string()),
                                }
                            })
                            .unwrap_or_default();
                            set_dlg_text(hdlg, ID_V_FAULT, &fault);
                        }
                    }
                    let at = crate::filters_read(|e| e.selected()).flatten();
                    filters_refresh(hdlg, at);
                    1
                }
                (ID_V_APPLY, _) => {
                    crate::filters_apply(owner);
                    1
                }
                (IDOK, _) => {
                    crate::filters_apply(owner);
                    unsafe {
                        let _ = EndDialog(hdlg, IDOK as isize);
                    }
                    1
                }
                (IDCANCEL, _) => {
                    unsafe {
                        let _ = EndDialog(hdlg, IDCANCEL as isize);
                    }
                    1
                }
                _ => 0,
            }
        }
        _ => 0,
    }
}

pub fn show_rules_dialog(owner: HWND) {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LISTVIEW_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&icc);
    }
    let t = template("Highlight rules", 420, 250, &rules_dialog_items());
    // Leaked deliberately: a modeless dialog outlives this call, and its proc reads this for as
    // long as the window is up. `rules_proc` frees it on `WM_NCDESTROY`.
    let state = Box::into_raw(Box::new(RulesState {
        owner,
        custom: [COLORREF(0x00FF_FFFF); 16],
        swatch: [None, None],
    }));
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(rules_proc),
            LPARAM(state as isize),
        );
    }
}

/// Rebuilds the list from the live editor and points every field at `keep`.
///
/// **One refresh, called by every verb.** Define Format's comment makes the argument and it holds
/// here: the alternative is a dialog where four of the six buttons update the screen and the fifth
/// ships broken.
/// Folds a message onto one line, collapsing the runs of whitespace that held its shape.
///
/// A `Static` is one line high and a list-view cell has no lines at all, so a message written for
/// a terminal arrives at both of them with its tail cut off. `regex`'s parse errors are the case
/// that matters here: four lines with a caret diagram in the middle and the actual complaint —
/// `error: unclosed group` — on the last of them.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One list row per rule: **On, Pattern, Kind, Colour, Problem**.
///
/// Pure, and separately, because three of the things it decides are requirements rather than
/// presentation, and the drawn overlay it replaces had each of them under test:
///
/// - **A rule still being filled in shows its name rather than a blank line.** A new rule is added
///   with an empty pattern and the caret in it; a row that rendered as nothing would look like the
///   Add button had failed.
/// - **A broken rule carries its error on its own row**, which is §5's "checked as you type, with
///   the error shown inline — never on OK". The fault line under the list says it too, but only
///   for the selected rule; a set with three bad patterns has to show three.
/// - **Both colours, or one, or neither**, and a rule with neither is the one `Spec::compile`
///   rejects — so the column being empty is the visible half of the error beside it.
/// - **The Colour cell carries a word, not a number.** It used to read `#d75f5f on #1c1c1c`, which
///   is a description of a colour rather than a colour — the owner's objection on 2026-08-27, and a
///   fair one: nobody reads hex and pictures a shade. The cell now holds a fixed sample word and
///   [`rules_row_swatches`] says what to paint it in, so the column shows the rule as the grid will
///   actually draw it. The exact numbers stay one click away in the standard colour picker, which
///   is where a person who wants a number goes anyway.
pub fn rules_row_cells(editor: &tailhawk_core::ruleset::Editor) -> Vec<[String; 5]> {
    editor
        .rows()
        .iter()
        .map(|row| {
            let colour = match (row.fg, row.bg) {
                (None, None) => String::new(),
                _ => SWATCH_TEXT.to_owned(),
            };
            [
                if row.enabled { "on" } else { "off" }.to_owned(),
                if row.pattern.is_empty() {
                    row.name.to_owned()
                } else {
                    row.pattern.to_owned()
                },
                match (row.where_, row.literal) {
                    (true, _) => "where",
                    (false, true) => "Ab",
                    (false, false) => ".*",
                }
                .to_owned(),
                colour,
                one_line(row.error.unwrap_or_default()),
            ]
        })
        .collect()
}

/// What one stage of the custom-draw conversation should be answered with.
///
/// **A value rather than a side effect**, so the whole of this decision can be exercised with no
/// window, no list view and no `NMLVCUSTOMDRAW` to point at. The shell half below does nothing but
/// copy the colours into the structure and hand back the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swatch {
    /// Ask the control to say something about each **item**.
    Items,
    /// Ask it to say something about each **subitem** of the item it is on.
    ///
    /// Spelled with the same bit as [`Swatch::Items`], which is comctl32's doing and not ours; the
    /// two are named apart because they are not the same instruction and a reader should not have
    /// to know they collide.
    Subitems,
    /// Paint this cell's text and background; `None` leaves the control's own choice alone.
    Tint(Option<u32>, Option<u32>),
    /// Nothing to say; the control draws the cell as it would have.
    Leave,
}

impl Swatch {
    /// The `CDRF_*` code this answer is spelled as.
    pub fn code(self) -> isize {
        match self {
            Swatch::Items => CDRF_NOTIFYITEMDRAW,
            Swatch::Subitems => CDRF_NOTIFYSUBITEMDRAW,
            Swatch::Tint(..) => CDRF_NEWFONT,
            Swatch::Leave => CDRF_DODEFAULT,
        }
    }
}

/// The item state a tinted cell is drawn with.
///
/// **This is the whole of the swatch bug, and it was invisible on paper.** The list view carries
/// `LVS_EX_FULLROWSELECT`, so the selected row's every cell — the Colour cell included — is painted
/// in the system highlight, and comctl32 does that *after* taking the colours custom draw handed
/// it. The first rule in the owner's own file sets only a foreground, the dialog selects row 0 when
/// it opens, and so the one swatch he was looking at was drawn in selection blue and white. The
/// background swatch on the unselected row below it was painting correctly the whole time.
///
/// A swatch whose colour depends on which row is selected is not a swatch. So the selection and
/// focus states are dropped for this one cell, and the other four keep the highlight — the row
/// still reads as selected, and the sample still reads as the colour it is advertising.
pub fn tinted_state(state: u32) -> u32 {
    state & !(CDIS_SELECTED | CDIS_FOCUS)
}

/// Which cell the swatch belongs in, and what to paint it.
///
/// Only the Colour column is claimed; every other cell is left to the control, which is what keeps
/// the rest of the row looking like a list view rather than like something we drew.
pub fn rules_swatch_for(
    stage: u32,
    subitem: i32,
    at: usize,
    swatches: &[Option<(Option<u32>, Option<u32>)>],
) -> Swatch {
    match stage {
        CDDS_PREPAINT => Swatch::Items,
        CDDS_ITEMPREPAINT => Swatch::Subitems,
        stage if stage == CDDS_ITEMPREPAINT | CDDS_SUBITEM => {
            if subitem != RULES_COLOUR_COLUMN {
                return Swatch::Leave;
            }
            match swatches.get(at).copied().flatten() {
                Some((None, None)) | None => Swatch::Leave,
                Some((fg, bg)) => Swatch::Tint(fg, bg),
            }
        }
        _ => Swatch::Leave,
    }
}

/// Answers one stage of the list view's custom-draw conversation.
fn rules_custom_draw(lparam: LPARAM) -> isize {
    let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
    let swatches = crate::rules_read(rules_row_swatches).unwrap_or_default();
    let answer = rules_swatch_for(
        draw.nmcd.dwDrawStage.0,
        draw.iSubItem,
        draw.nmcd.dwItemSpec,
        &swatches,
    );
    if let Swatch::Tint(fg, bg) = answer {
        if let Some(fg) = fg {
            draw.clrText = COLORREF(fg);
        }
        if let Some(bg) = bg {
            draw.clrTextBk = COLORREF(bg);
        }
        draw.nmcd.uItemState = NMCUSTOMDRAW_DRAW_STATE_FLAGS(tinted_state(draw.nmcd.uItemState.0));
    }
    answer.code()
}

/// A filter that is off is drawn in the hint ink — the whole row, text and columns alike.
///
/// **§7.1 keeps a disabled filter's place and its text**, which means the list has to show two
/// kinds of row that differ in one check box. The check box is the statement; this is what makes it
/// legible at a glance across a dozen filters, and it is the one thing taken straight from the
/// owner's WinTail screenshot, where the disabled filters are grey.
///
/// `dim` is passed in rather than read here so the decision stays a pure one — the theme is a
/// global and this is the part worth testing.
pub fn filters_dim_for(stage: u32, at: usize, enabled: &[bool], dim: u32) -> Swatch {
    match stage {
        CDDS_PREPAINT => Swatch::Items,
        // The whole row at once: `clrText` set at item stage carries every column, and there is no
        // one cell this belongs to the way the rules editor's swatch belongs to Colour.
        CDDS_ITEMPREPAINT => match enabled.get(at) {
            Some(false) => Swatch::Tint(Some(dim), None),
            _ => Swatch::Leave,
        },
        _ => Swatch::Leave,
    }
}

/// Answers one stage of the filters list's custom-draw conversation.
fn filters_custom_draw(lparam: LPARAM) -> isize {
    let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
    let enabled =
        crate::filters_read(|editor| editor.rows().iter().map(|c| c.enabled).collect::<Vec<_>>())
            .unwrap_or_default();
    let answer = filters_dim_for(
        draw.nmcd.dwDrawStage.0,
        draw.nmcd.dwItemSpec,
        &enabled,
        colourref_theme(tailhawk_core::theme::theme().field_hint),
    );
    // **The selection state is kept**, where the rules editor's swatch drops it: a disabled filter
    // that is also the selected one should still read as selected, and the highlight saying so
    // over dim text is the right answer rather than a swatch's problem.
    if let Swatch::Tint(Some(fg), _) = answer {
        draw.clrText = COLORREF(fg);
    }
    answer.code()
}

/// The Colour column's index in the rules list — the one cell custom draw claims.
const RULES_COLOUR_COLUMN: i32 = 3;

/// The word the Colour cell holds, so the swatch has something to tint.
///
/// A cell with no text cannot be coloured at all — a list view tints *text*, and an empty subitem
/// draws nothing to tint. So the sample is a word rather than a blank, and it is the same word on
/// every row so that the eye compares colours instead of reading.
const SWATCH_TEXT: &str = "Sample";

/// What to paint the Colour cell in, per row, in `COLORREF` order — or `None` for a rule that has
/// chosen no colours and so has nothing to show.
///
/// `None` **inside** a pair means "leave that half alone": a rule with only a foreground keeps the
/// list's own background, and one with only a background keeps the list's own text colour. Painting
/// a guessed white behind a foreground-only rule would show the user a background they never chose,
/// and the rules file is explicit that an unset colour is unset rather than defaulted.
pub fn rules_row_swatches(
    editor: &tailhawk_core::ruleset::Editor,
) -> Vec<Option<(Option<u32>, Option<u32>)>> {
    editor
        .rows()
        .iter()
        .map(|row| match (row.fg, row.bg) {
            (None, None) => None,
            (fg, bg) => Some((fg.map(colourref), bg.map(colourref))),
        })
        .collect()
}

thread_local! {
    /// Set while the Filters dialog writes its own controls, so the notifications that come back
    /// are not read as the reader typing. **The sixth instance of this**, after `RULES_QUIET`,
    /// `FORMAT_QUIET`, `APPS_QUIET`, `COLUMNS_QUIET` and `SOURCES_QUIET` — and this dialog was the
    /// one without one.
    ///
    /// **What it cost was the polarity of every filter in the list.** `filters_show_selected`
    /// writes the text box and sets the radio pair *afterwards*, so the `EN_CHANGE` from its own
    /// write re-entered `filters_take_field`, which read the radios while they still described the
    /// row being left — and wrote that answer onto the row just selected. Open `All filters…` over
    /// an include filter and press OK, having touched nothing: both radios are still unchecked at
    /// that moment, so the row was turned into an exclude filter and the view inverted. The radio
    /// and the list's own Polarity column both read correctly throughout, because neither is
    /// re-read after the clobber — there was nothing on screen to say so.
    static FILTERS_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `write`, with every notification it provokes marked as the dialog's own.
///
/// **Restores rather than clears**, unlike `sources_quietly`: [`filters_refresh`] ends by calling
/// [`filters_show_selected`], which is quiet in its own right, and a plain `set(false)` on the way
/// out of the inner call would unmute the rest of the outer one.
fn filters_quietly<R>(write: impl FnOnce() -> R) -> R {
    let was = FILTERS_QUIET.with(|q| q.replace(true));
    let out = write();
    FILTERS_QUIET.with(|q| q.set(was));
    out
}

/// Rebuilds the filter list and points the fields at the selected row.
///
/// **One refresh, called by every verb**, for the reason the rules editor gives: the alternative is
/// a dialog where some buttons update the screen and one ships broken.
///
/// **Quiet throughout, because `lv_select` raises `LVN_ITEMCHANGED` synchronously** — the same
/// notification a user's click raises. Without the guard the dialog answers its own bookkeeping as
/// though someone had clicked a row, and re-points every field from it. **That sentence has been
/// on this function since it was written and there was no guard**: two doc comments had run
/// together here, the first describing protection the code did not have. It does now.
fn filters_refresh(hdlg: HWND, keep: Option<usize>) {
    filters_quietly(|| filters_refill(hdlg, keep));
}

fn filters_refill(hdlg: HWND, keep: Option<usize>) {
    filters_fill_list(hdlg, keep);
    filters_fill_selected(hdlg);
}

/// The list alone, without touching a single field.
///
/// **Separate because the text box is being typed into.** A refresh that reaches
/// [`filters_fill_selected`] writes `ID_V_TEXT`, and writing an edit control moves its caret to the
/// end — so the full refresh cannot run on `EN_CHANGE`, and before this nothing did, leaving the
/// row's own text and the two option boxes behind by however much had been typed.
fn filters_fill_list(hdlg: HWND, keep: Option<usize>) {
    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_V_LIST)) }) else {
        return;
    };
    let Some(rows) = crate::filters_read(filter_row_cells) else {
        return;
    };
    let Some(enabled) =
        crate::filters_read(|editor| editor.rows().iter().map(|c| c.enabled).collect::<Vec<_>>())
    else {
        return;
    };
    lv_reset(list);
    // The widths come from the width the list has, for the reason `sources_fill` gives — and the
    // scrollbar is costed whether or not one is showing, so the columns do not jump as filters are
    // added.
    let mut client = RECT::default();
    let measured = if unsafe { GetClientRect(list, &mut client) }.is_ok() {
        client.right - client.left
    } else {
        0
    };
    let bar = unsafe { GetSystemMetrics(SM_CXVSCROLL) };
    let widths = tailhawk_core::filter::column_widths(measured - bar);
    for (at, title) in ["Filter", "Match case", "Regular expression", "Type"]
        .iter()
        .enumerate()
    {
        lv_column(list, at as i32, title, widths[at]);
    }
    for (i, cells) in rows.iter().enumerate() {
        lv_row(list, i as i32, cells);
        // §7.1's enabled mark, as the check box in the first column: the mark the old panel drew
        // as `[x]`, now the one a list view draws for itself.
        lv_check(list, i as i32, enabled[i]);
    }
    if let Some(at) = keep.filter(|&a| a < rows.len()) {
        lv_select(list, at);
    }
}

/// Points the field, the polarity pair and the enabled box at the selected filter, greying them all
/// when there is none — §10's empty state, one press of Remove away — and sets the all / any pair
/// for the whole list, which is not a row's but is read from the same editor in the same pass.
fn filters_show_selected(hdlg: HWND) {
    filters_quietly(|| filters_fill_selected(hdlg));
}

fn filters_fill_selected(hdlg: HWND) {
    let shown = crate::filters_read(|editor| {
        editor
            .selected()
            .and_then(|at| editor.rows().get(at))
            .map(|chip| {
                (
                    chip.source.clone(),
                    chip.polarity == tailhawk_core::filter::Polarity::Include,
                    chip.enabled,
                    tailhawk_core::filter::phrase_of(&chip.source),
                )
            })
    })
    .flatten();

    let has = shown.is_some();
    let rows = crate::filters_read(|editor| editor.rows().len()).unwrap_or(0);
    let at = crate::filters_read(|editor| editor.selected()).flatten();
    // **A dialog opened to add has a live field and pair with nothing selected**: the row they
    // describe is the one the first keystroke will make, carrying the pair's polarity.
    let pending = crate::filters_read(|editor| editor.pending()).flatten();
    let typing = has || pending.is_some();
    // **The moves grey at the ends of the list rather than disappearing**, so the pair keeps its
    // shape from row to row — and `Remove all` is nothing to press with nothing in the list.
    for (id, on) in [
        (ID_V_TEXT, typing),
        (ID_V_INCLUDE, typing),
        (ID_V_EXCLUDE, typing),
        (ID_V_ENABLED, has),
        (ID_V_REMOVE, has),
        (ID_V_EDIT, has),
        (ID_V_UP, at.is_some_and(|a| a > 0)),
        (ID_V_DOWN, at.is_some_and(|a| a + 1 < rows)),
        (ID_V_REMOVE_ALL, rows > 0),
    ] {
        unsafe {
            let _ = EnableWindow(GetDlgItem(hdlg, i32::from(id)).unwrap_or_default(), on);
        }
    }
    // **A control that disables itself takes the keyboard with it.** `Down` on the last row,
    // `Up` on the first and `Remove all` on anything all grey the very button that was just
    // pressed — and Windows leaves a disabled window holding the focus, which means no focus at
    // all: the dialog stops answering `Tab`, `Space` and `Esc` until something is clicked. So
    // whenever the focused control has just been turned off, the keyboard goes to the list, which
    // is where the next act is anyway.
    unsafe {
        let focused = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
        if !focused.is_invalid()
            && !windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(focused).as_bool()
        {
            if let Ok(list) = GetDlgItem(hdlg, i32::from(ID_V_LIST)) {
                let _ = SetFocus(list);
            }
        }
    }
    let (text, include, enabled, _) = shown.unwrap_or_default();
    let include = include || pending == Some(tailhawk_core::filter::Polarity::Include);
    // **The pair and the boxes first, the text last.** `FILTERS_QUIET` is what actually makes this
    // safe, and this order is what makes it safe without it: the text box is the only control here
    // whose write notifies, and the handler it reaches reads the others. In the other order — which
    // is how this was written — the re-entry read a radio pair still describing the row being left
    // and wrote that answer onto the row just selected.
    let any = crate::filters_read(|e| e.combine()).unwrap_or_default()
        == tailhawk_core::filter::Combine::Any;
    for (id, on) in [
        (ID_V_INCLUDE, include && typing),
        (ID_V_EXCLUDE, !include && typing),
        (ID_V_ENABLED, enabled && has),
        (ID_V_ALL, !any),
        (ID_V_ANY, any),
    ] {
        unsafe {
            SendDlgItemMessageW(
                hdlg,
                i32::from(id),
                BM_SETCHECK,
                WPARAM(usize::from(on)),
                LPARAM(0),
            );
        }
    }
    filters_fill_options(hdlg);
    set_dlg_text(hdlg, ID_V_TEXT, &text);
}

/// Rewrites the selected row's four cells from the model, and nothing else.
///
/// The one thing a keystroke in the phrase box can change on screen, written the cheap way: see
/// [`lv_set_row`] for why a refill is the wrong tool for a list somebody is typing into.
fn filters_fill_row(hdlg: HWND) {
    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_V_LIST)) }) else {
        return;
    };
    let Some(Some((at, cells))) = crate::filters_read(|editor| {
        let at = editor.selected()?;
        Some((at, filter_row_cells(editor).into_iter().nth(at)?))
    }) else {
        return;
    };
    lv_set_row(list, at as i32, &cells);
}

/// Points the two option boxes at what the selected filter's text actually says.
///
/// **Its own function because `EN_CHANGE` needs exactly this and nothing else.** `/err/i` is a
/// regular expression from the keystroke that closes it, and the boxes should say so while the
/// phrase box is still being typed into — which rules out any refresh that writes that box.
///
/// **Neither box is offered for an expression that is not a phrase.** `level >= Warning` is not a
/// regular expression and is not case-sensitive-or-not; a tick would wrap a comparison in slashes
/// and turn it into a search for its own spelling. `Edit…` is the route for those.
fn filters_fill_options(hdlg: HWND) {
    let phrase = crate::filters_read(|editor| {
        editor
            .selected()
            .and_then(|at| editor.rows().get(at))
            .map(|chip| tailhawk_core::filter::phrase_of(&chip.source))
    })
    .flatten();
    let offered = phrase.as_ref().is_some_and(|p| !p.structured);
    let (regex, match_case) = phrase
        .map(|p| (p.regex, p.match_case))
        .unwrap_or((false, false));
    for (id, on) in [
        (ID_V_CASE, match_case && offered),
        (ID_V_REGEX, regex && offered),
    ] {
        unsafe {
            let _ = EnableWindow(GetDlgItem(hdlg, i32::from(id)).unwrap_or_default(), offered);
            SendDlgItemMessageW(
                hdlg,
                i32::from(id),
                BM_SETCHECK,
                WPARAM(usize::from(on)),
                LPARAM(0),
            );
        }
    }
}

/// Rewrites the selected filter when one of the two option boxes is clicked.
///
/// **The words survive the rewrite**: `filter::phrase_source` composes and `phrase_of` reads, and
/// the two are inverses, which is why they are one pair of functions in the model rather than two
/// in the dialog. What *does* change is the kind of filter, when the only way to say what the box
/// asks for is a different kind — `Match case` over plain text, which the grammar can only express
/// as a regex.
///
/// **It answers `false` when the phrase box holds something that will not parse.** The box is
/// committed on every keystroke, so a fault means the model still holds the *previous* text — and
/// rewriting that and refilling the dialog would throw away what the reader was in the middle of
/// typing. The caller leaves the box alone and puts the tick back instead.
fn filters_take_option(hdlg: HWND) -> bool {
    let typed = dlg_text(hdlg, ID_V_TEXT);
    let parses = typed.trim().is_empty()
        || tailhawk_core::filter::Chip::parse(&typed, tailhawk_core::filter::Polarity::Include)
            .is_ok();
    if !parses {
        return false;
    }
    let checked = |id: u16| unsafe {
        SendDlgItemMessageW(hdlg, i32::from(id), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
    };
    let regex = checked(ID_V_REGEX);
    let match_case = checked(ID_V_CASE);
    let fault = crate::filters_write(|editor| {
        let Some(chip) = editor.selected().and_then(|at| editor.rows().get(at)) else {
            return String::new();
        };
        let phrase = tailhawk_core::filter::phrase_of(&chip.source);
        if phrase.structured {
            return String::new();
        }
        let source = tailhawk_core::filter::phrase_source(&phrase.text, regex, match_case);
        match editor.retext(&source) {
            Ok(()) => String::new(),
            Err(e) => one_line(&e.to_string()),
        }
    })
    .unwrap_or_default();
    set_dlg_text(hdlg, ID_V_FAULT, &fault);
    true
}

/// Reads the field and the pair back into the editor, reporting a fault rather than destroying the
/// row it would have replaced.
///
/// **Called before the selection moves**, or an edit made to the row being left is lost the moment
/// another row is clicked — which is the half of this the sources dialog learned the hard way.
fn filters_take_field(hdlg: HWND) {
    let text = dlg_text(hdlg, ID_V_TEXT);
    let include = unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_V_INCLUDE),
            BM_GETCHECK,
            WPARAM(0),
            LPARAM(0),
        )
        .0 == 1
    };
    let polarity = if include {
        tailhawk_core::filter::Polarity::Include
    } else {
        tailhawk_core::filter::Polarity::Exclude
    };
    let fault = crate::filters_write(|editor| {
        editor.set_polarity(polarity);
        match editor.retext(&text) {
            Ok(()) => String::new(),
            Err(e) => one_line(&e.to_string()),
        }
    })
    .unwrap_or_default();
    set_dlg_text(hdlg, ID_V_FAULT, &fault);
}

fn rules_fill_list(hdlg: HWND, keep: Option<usize>) {
    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_R_LIST)) }) else {
        return;
    };
    let Some(rows) = crate::rules_read(rules_row_cells) else {
        return;
    };
    rules_quietly(|| {
        lv_reset(list);
        // Widths are **pixels**, so they are read against the system font rather than the
        // dialog's units: `Kind` needs more than the four characters of its own title suggest.
        lv_column(list, 0, "On", 40);
        lv_column(list, 1, "Pattern", 190);
        lv_column(list, 2, "Kind", 56);
        lv_column(list, 3, "Colour", 130);
        lv_column(list, 4, "Problem", 200);
        for (i, cells) in rows.iter().enumerate() {
            lv_row(list, i as i32, cells);
        }
        if let Some(at) = keep.filter(|&a| a < rows.len()) {
            lv_select(list, at);
        }
    });
}

fn rules_refresh(hdlg: HWND, keep: Option<usize>) {
    rules_fill_list(hdlg, keep);
    rules_show_selected(hdlg);
}

/// Refills the set switcher from the editor, keeping the set in front selected.
fn rules_fill_sets(hdlg: HWND) {
    let Some((names, current)) = crate::rules_read(|editor| {
        (
            editor
                .set_names()
                .iter()
                .map(|s| (*s).to_owned())
                .collect::<Vec<_>>(),
            editor.current_set(),
        )
    }) else {
        return;
    };
    rules_quietly(|| combo_fill(hdlg, ID_R_SET, &names, current));
}

/// Points the top row at the set in front: the switcher, its name, and what the Default set
/// cannot have done to it — renamed, deleted, or bound, since it applies everywhere.
fn rules_show_set(hdlg: HWND) {
    rules_fill_sets(hdlg);
    let Some((name, is_default, bound)) = crate::rules_read(|editor| {
        (
            editor.current_name().to_owned(),
            editor.current_set() == 0,
            editor.apply_to().len(),
        )
    }) else {
        return;
    };
    rules_quietly(|| unsafe {
        let w = wsz(if is_default { "" } else { name.as_str() });
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_R_SETNAME), PCWSTR(w.as_ptr()));
        let apply = match (is_default, bound) {
            (true, _) => "Applies everywhere".to_owned(),
            (false, 0) => "Appl&y to ▾ (none)".to_owned(),
            (false, n) => format!("Appl&y to ▾ ({n})"),
        };
        let w = wsz(&apply);
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_R_APPLYTO), PCWSTR(w.as_ptr()));
    });
    for id in [ID_R_SETNAME, ID_R_DELSET, ID_R_APPLYTO] {
        unsafe {
            let _ = EnableWindow(
                GetDlgItem(hdlg, i32::from(id)).unwrap_or_default(),
                !is_default,
            );
        }
    }
}

/// A popup menu of `items` under the control `anchor`, each ticked when its flag says so.
/// Reports which was chosen, or `None` when the menu was dismissed.
fn rules_popup(hdlg: HWND, anchor: u16, items: &[(String, bool)]) -> Option<usize> {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return None;
    };
    for (i, (label, checked)) in items.iter().enumerate() {
        let w = wsz(label);
        let flags = if *checked {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING
        };
        unsafe {
            let _ = AppendMenuW(menu, flags, i + 1, PCWSTR(w.as_ptr()));
        }
    }
    let mut rect = RECT::default();
    unsafe {
        let _ = GetWindowRect(
            GetDlgItem(hdlg, i32::from(anchor)).unwrap_or_default(),
            &mut rect,
        );
    }
    let chosen = unsafe {
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            rect.left,
            rect.bottom,
            0,
            hdlg,
            None,
        )
    };
    unsafe {
        let _ = DestroyMenu(menu);
    }
    usize::try_from(chosen.0)
        .ok()
        .filter(|&n| n > 0)
        .map(|n| n - 1)
}

/// Points the fields, the check boxes and the fault line at the selected rule, and greys them all
/// when there is no rule to point at — §10's empty state, which a set with every rule removed
/// reaches in one press of Remove.
fn rules_show_selected(hdlg: HWND) {
    let Some(shown) = crate::rules_read(|editor| {
        let rows = editor.rows();
        rows.get(editor.selected()).map(|row| {
            (
                row.name.to_owned(),
                row.pattern.to_owned(),
                row.fg.map(tailhawk_core::rules::hex).unwrap_or_default(),
                row.bg.map(tailhawk_core::rules::hex).unwrap_or_default(),
                row.enabled,
                row.whole_line,
                row.case_insensitive,
                row.literal,
                row.where_,
                one_line(row.error.unwrap_or_default()),
            )
        })
    }) else {
        return;
    };

    let has = shown.is_some();
    let (name, pattern, fg, bg, enabled, whole, case, literal, where_, error) =
        shown.unwrap_or_default();
    // **A `where` rule has no text to be whole-line, literal or case-insensitive about**, so the
    // three toggles are greyed for it rather than left to look as if they did something.
    for (id, on) in [
        (ID_R_NAME, has),
        (ID_R_PATTERN, has),
        (ID_R_FG, has),
        (ID_R_BG, has),
        (ID_R_FGPICK, has),
        (ID_R_BGPICK, has),
        (ID_R_ENABLED, has),
        (ID_R_WHOLE, has && !where_),
        (ID_R_CASE, has && !where_),
        (ID_R_LITERAL, has && !where_),
        (ID_R_WHERE, has),
        (ID_R_REMOVE, has),
        (ID_R_UP, has),
        (ID_R_DOWN, has),
        (ID_R_MOVETO, has),
    ] {
        unsafe {
            let _ = EnableWindow(GetDlgItem(hdlg, i32::from(id)).unwrap_or_default(), on);
        }
    }

    rules_quietly(|| unsafe {
        rules_set_swatches(hdlg, &fg, &bg);
        let pattern_label = if where_ { "Where:" } else { "&Pattern:" };
        for (id, text) in [
            (ID_R_NAME, name.as_str()),
            (ID_R_PATTERN, pattern.as_str()),
            (ID_R_PATLABEL, pattern_label),
        ] {
            let w = wsz(text);
            let _ = SetDlgItemTextW(hdlg, i32::from(id), PCWSTR(w.as_ptr()));
        }
    });
    for (id, on) in [
        (ID_R_ENABLED, enabled),
        (ID_R_WHOLE, whole),
        (ID_R_CASE, case),
        (ID_R_LITERAL, literal),
        (ID_R_WHERE, where_),
    ] {
        unsafe {
            SendDlgItemMessageW(
                hdlg,
                i32::from(id),
                BM_SETCHECK,
                WPARAM(usize::from(on)),
                LPARAM(0),
            );
        }
    }
    let w = wsz(&error);
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_R_ERROR), PCWSTR(w.as_ptr()));
    }
}

/// Opens the standard colour picker on the rule's current colour and writes what comes back.
fn rules_pick_colour(hdlg: HWND, state: &mut RulesState, which: tailhawk_core::ruleset::Cell) {
    let seeded = crate::rules_read(|editor| {
        editor.rows().get(editor.selected()).and_then(|row| {
            if which == tailhawk_core::ruleset::Cell::Fg {
                row.fg
            } else {
                row.bg
            }
        })
    })
    .flatten();
    let mut chosen = COLORREF(seeded.map_or(0x00FF_FFFF, colourref));
    let mut cc = CHOOSECOLORW {
        lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hdlg,
        rgbResult: chosen,
        lpCustColors: state.custom.as_mut_ptr(),
        // The full picker rather than the swatch grid: §5's colours are arbitrary hex, and a
        // sixteen-square palette cannot express one.
        Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
        ..Default::default()
    };
    if !unsafe { ChooseColorW(&mut cc) }.as_bool() {
        return;
    }
    chosen = cc.rgbResult;
    let hex = tailhawk_core::rules::hex(from_colourref(chosen.0));
    crate::rules_apply(state.owner, |editor| editor.set_cell(which, &hex));
    let at = crate::rules_read(|editor| editor.selected());
    rules_refresh(hdlg, at);
}

/// A colour as `COLORREF` — `0x00bbggrr`, which is the reverse of the `#rrggbb` the rules file
/// and every other surface here use.
/// Dresses a dialog and everything in it to match the app, and keeps the brush its
/// `WM_CTLCOLOR*` answers need. Call from `WM_INITDIALOG`; the return value is untouched.
///
/// **`chrome_bg`, not `pane_bg`.** A dialog is chrome — the same family as the toolbar and the
/// status bar — rather than part of the log pane, which has its own ground.
///
/// **One brush per dialog, freed by [`drop_dialog_brush`] on `WM_DESTROY`**, because a brush
/// shared between surfaces was deleted by whichever one closed first and the rest went on
/// painting with a freed GDI object.
fn theme_dialog(hdlg: HWND) {
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    let theme = tailhawk_core::theme::theme();
    crate::controls::apply_theme_tree(
        hdlg,
        theme.dark,
        colourref_theme(theme.pane_bg),
        colourref_theme(theme.ink),
    );
    let solid = |c| unsafe { CreateSolidBrush(windows::Win32::Foundation::COLORREF(c)) };
    let paint = Box::new(DialogPaint {
        chrome: solid(colourref_theme(theme.chrome_bg)),
        field: solid(colourref_theme(theme.field_bg)),
    });
    drop_dialog_brush(hdlg);
    unsafe {
        SetWindowLongPtrW(
            hdlg,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            Box::into_raw(paint) as isize,
        );
    }
}

/// The two brushes a themed dialog answers `WM_CTLCOLOR*` with.
///
/// **Two, because a field is not the ground.** The first screenshot of this work had a dark dialog
/// with a white edit box sitting in it: `DarkMode_CFD` on an edit is documented in plenty of places
/// and does not darken the field here. Painting it does. `GWLP_USERDATA` is one slot, so it holds a
/// pointer to this pair rather than a single `HBRUSH`.
struct DialogPaint {
    /// The dialog's own ground, and what statics are drawn over.
    chrome: windows::Win32::Graphics::Gdi::HBRUSH,
    /// Edit boxes and list boxes — recessed, a shade off the ground, as a field should read.
    field: windows::Win32::Graphics::Gdi::HBRUSH,
}

/// The `WM_CTLCOLORDLG | WM_CTLCOLORSTATIC` answer: the ink and ground, then the brush.
///
/// Returns `0` in the light theme, which is a dialog procedure's way of saying *not handled* — so
/// the system paints it, and the light look is the system's own rather than a reproduction of it.
/// The colour a swatch should be painted, or `None` when the rule sets none.
///
/// **An unset colour shows nothing rather than guessing.** A rule may set only a background, and a
/// swatch filled with the window's own colour would claim a choice nobody made.
fn swatch_colour(text: &str) -> Option<u32> {
    tailhawk_core::rules::colour(text).map(colourref)
}

/// Paints the two swatches to the colours the selected rule uses.
///
/// **An unset colour shows nothing rather than guessing.** A rule may set only a background, and a
/// swatch filled with the window's own colour would claim a choice nobody made — so an empty value
/// leaves the box unpainted and the theme draws it like any other static.
///
/// The old brush is freed only after the new one is in place, so nothing is ever handed a deleted
/// handle.
fn rules_set_swatches(hdlg: HWND, fg: &str, bg: &str) {
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject};
    let Some(state) = rules_state(hdlg) else {
        return;
    };
    for (slot, (id, text)) in [(ID_R_FG, fg), (ID_R_BG, bg)].into_iter().enumerate() {
        let wanted = swatch_colour(text);
        let previous = state.swatch[slot];
        state.swatch[slot] = wanted
            .map(|rgb| unsafe { CreateSolidBrush(windows::Win32::Foundation::COLORREF(rgb)) });
        if let Some(old) = previous {
            unsafe {
                let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(old.0));
            }
        }
        if let Ok(control) = unsafe { GetDlgItem(hdlg, i32::from(id)) } {
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(control, None, true);
            }
        }
    }
}

/// The brush for a swatch, when the control being drawn is one.
///
/// **Asked before [`dialog_colours`], and that matters**: that function returns early in light mode,
/// so a swatch handled after it would be painted in dark mode only.
fn rules_swatch_brush(hdlg: HWND, lparam: LPARAM) -> Option<isize> {
    let control = HWND(lparam.0 as *mut core::ffi::c_void);
    let id = unsafe { windows::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(control) } as u16;
    let slot = match id {
        ID_R_FG => 0,
        ID_R_BG => 1,
        _ => return None,
    };
    let state = rules_state(hdlg)?;
    state.swatch[slot].map(|brush| brush.0 as isize)
}

fn dialog_colours(hdlg: HWND, msg: u32, wparam: WPARAM) -> isize {
    use windows::Win32::Graphics::Gdi::{SetBkColor, SetTextColor, HDC};
    use windows::Win32::UI::WindowsAndMessaging::{WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX};
    let theme = tailhawk_core::theme::theme();
    if !theme.dark {
        return 0;
    }
    let paint =
        unsafe { GetWindowLongPtrW(hdlg, windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA) }
            as *const DialogPaint;
    if paint.is_null() {
        return 0;
    }
    // A field is drawn on its own ground; everything else on the dialog's.
    let field = msg == WM_CTLCOLOREDIT || msg == WM_CTLCOLORLISTBOX;
    let ground = if field {
        theme.field_bg
    } else {
        theme.chrome_bg
    };
    let dc = HDC(wparam.0 as *mut core::ffi::c_void);
    unsafe {
        SetTextColor(
            dc,
            windows::Win32::Foundation::COLORREF(colourref_theme(theme.ink)),
        );
        SetBkColor(
            dc,
            windows::Win32::Foundation::COLORREF(colourref_theme(ground)),
        );
        let brush = if field {
            (*paint).field
        } else {
            (*paint).chrome
        };
        brush.0 as isize
    }
}

/// Frees what [`theme_dialog`] created. Call from `WM_DESTROY`.
fn drop_dialog_brush(hdlg: HWND) {
    use windows::Win32::Graphics::Gdi::{DeleteObject, HGDIOBJ};
    let old = unsafe {
        SetWindowLongPtrW(
            hdlg,
            windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            0,
        )
    };
    if old == 0 {
        return;
    }
    let paint = unsafe { Box::from_raw(old as *mut DialogPaint) };
    unsafe {
        let _ = DeleteObject(HGDIOBJ(paint.chrome.0));
        let _ = DeleteObject(HGDIOBJ(paint.field.0));
    }
}

/// A theme colour as a `COLORREF`. Separate from [`colourref`] only because that one takes
/// `highlight::Colour` and this takes `theme::Colour`; they are the same four floats.
fn colourref_theme(c: tailhawk_core::theme::Colour) -> u32 {
    let byte = |v: f32| u32::from((v.clamp(0.0, 1.0) * 255.0).round() as u8);
    byte(c[0]) | (byte(c[1]) << 8) | (byte(c[2]) << 16)
}

fn colourref(c: tailhawk_core::highlight::Colour) -> u32 {
    let byte = |v: f32| u32::from((v.clamp(0.0, 1.0) * 255.0).round() as u8);
    byte(c[0]) | (byte(c[1]) << 8) | (byte(c[2]) << 16)
}

fn from_colourref(v: u32) -> tailhawk_core::highlight::Colour {
    let channel = |shift: u32| ((v >> shift) & 0xFF) as f32 / 255.0;
    [channel(0), channel(8), channel(16), 1.0]
}

unsafe extern "system" fn rules_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    use tailhawk_core::ruleset::Cell;
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            if let Some(brush) = rules_swatch_brush(hdlg, lparam) {
                return brush;
            }
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_R_LIST)) } {
                unsafe {
                    SendMessageW(
                        list,
                        LVM_SETEXTENDEDLISTVIEWSTYLE,
                        WPARAM(0),
                        LPARAM(LVS_EX_FULLROWSELECT as isize),
                    );
                }
            }
            rules_show_set(hdlg);
            let at = crate::rules_read(|editor| editor.selected());
            rules_refresh(hdlg, at.or(Some(0)));
            1
        }
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            // Painting is answered before the quiet guard, and must be: the guard exists to ignore
            // *selections the dialog made itself*, and a repaint is not a selection. Suppressing it
            // would leave the swatches uncoloured for exactly as long as the list was being rebuilt.
            if header.idFrom == usize::from(ID_R_LIST) && header.code == NM_CUSTOMDRAW {
                let answer = rules_custom_draw(lparam);
                unsafe {
                    SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_MSGRESULT), answer);
                }
                return 1;
            }
            // A selection the *dialog* made while rebuilding the list is not a selection the user
            // made, and answering it as one would re-point every field — including the one being
            // typed into. `rules_fill_list` holds the guard for exactly this.
            if RULES_QUIET.with(|q| q.get()) {
                return 0;
            }
            if header.idFrom == usize::from(ID_R_LIST) && header.code == LVN_ITEMCHANGED {
                if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_R_LIST)) } {
                    if let Some(at) = lv_selected(list) {
                        let Some(state) = rules_state(hdlg) else {
                            return 0;
                        };
                        crate::rules_apply(state.owner, |editor| editor.select(at));
                        rules_show_selected(hdlg);
                    }
                }
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = (wparam.0 >> 16) as u16;
            let Some(state) = rules_state(hdlg) else {
                return 0;
            };
            // A refresh writing the fields fires `EN_CHANGE` on each of them; without this the
            // dialog would write what it had just read straight back into the model, and mark a
            // set dirty for having been looked at.
            if RULES_QUIET.with(|q| q.get()) {
                return 0;
            }
            let owner = state.owner;
            let selected = crate::rules_read(|editor| editor.selected());

            match (id, u32::from(code)) {
                (ID_R_NAME | ID_R_PATTERN, EN_CHANGE) => {
                    let cell = if id == ID_R_NAME {
                        Cell::Name
                    } else {
                        Cell::Pattern
                    };
                    let text = read_dlg_text(hdlg, id);
                    crate::rules_apply(owner, |editor| editor.set_cell(cell, &text));
                    // The list and the fault line follow, but **the control being typed into is
                    // not written back to** — a caret does not survive having its text replaced
                    // from under it. `rules_refresh` writes every field, so only the list and the
                    // error are refreshed here.
                    rules_relist(hdlg, selected);
                    rules_say_error(hdlg);
                    1
                }
                (ID_R_ENABLED | ID_R_WHOLE | ID_R_CASE | ID_R_LITERAL | ID_R_WHERE, BN_CLICKED) => {
                    crate::rules_apply(owner, |editor| match id {
                        ID_R_ENABLED => editor.toggle_enabled(),
                        ID_R_WHOLE => editor.toggle_whole_line(),
                        ID_R_CASE => editor.toggle_case_insensitive(),
                        ID_R_WHERE => editor.toggle_where(),
                        _ => editor.toggle_literal(),
                    });
                    rules_refresh(hdlg, selected);
                    1
                }
                (ID_R_SET, CBN_SELCHANGE) => {
                    let (count, current) = crate::rules_read(|editor| {
                        (editor.set_names().len(), editor.current_set())
                    })
                    .unwrap_or((1, 0));
                    // **Re-picking the set in front changes nothing**, and a refresh then would
                    // reselect row 0 under fields still showing the row the reader had.
                    if let Some(chosen) =
                        combo_selected(hdlg, ID_R_SET, count).filter(|&at| at != current)
                    {
                        crate::rules_apply(owner, |editor| editor.choose_set(chosen));
                        rules_show_set(hdlg);
                        rules_refresh(hdlg, Some(0));
                    }
                    1
                }
                (ID_R_SETNAME, EN_CHANGE) => {
                    let text = read_dlg_text(hdlg, id);
                    crate::rules_apply(owner, |editor| editor.rename_set(&text));
                    // **The switcher follows the name; the field being typed into is left
                    // alone**, since a caret does not survive its text being replaced.
                    rules_fill_sets(hdlg);
                    1
                }
                (ID_R_NEWSET, BN_CLICKED) => {
                    crate::rules_apply(owner, |editor| {
                        let name = editor.fresh_set_name();
                        editor.add_set(name);
                    });
                    rules_show_set(hdlg);
                    rules_refresh(hdlg, Some(0));
                    // The name, selected whole, so the first keystroke replaces `Set N`.
                    unsafe {
                        let field = GetDlgItem(hdlg, i32::from(ID_R_SETNAME)).unwrap_or_default();
                        let _ = SetFocus(field);
                        SendMessageW(field, EM_SETSEL, WPARAM(0), LPARAM(-1));
                    }
                    1
                }
                (ID_R_DELSET, BN_CLICKED) => {
                    // **Focus leaves the button before it is greyed**: Windows drops the focus
                    // of a disabled control on the floor, and the keyboard would be stranded.
                    unsafe {
                        let _ = SetFocus(GetDlgItem(hdlg, i32::from(ID_R_SET)).unwrap_or_default());
                    }
                    crate::rules_apply(owner, |editor| editor.remove_set());
                    rules_show_set(hdlg);
                    rules_refresh(hdlg, Some(0));
                    1
                }
                (ID_R_APPLYTO, BN_CLICKED) => {
                    // **What the document in front offers, then whatever else the set is bound
                    // to**, each ticked when it is on; choosing one toggles it.
                    let offers = crate::rules_offers();
                    let bound =
                        crate::rules_read(|editor| editor.apply_to().to_vec()).unwrap_or_default();
                    let mut items: Vec<(String, String)> = offers
                        .iter()
                        .map(|o| (o.label.clone(), o.binding.clone()))
                        .collect();
                    for binding in &bound {
                        if !items.iter().any(|(_, b)| b == binding) {
                            items.push((binding.clone(), binding.clone()));
                        }
                    }
                    let shown: Vec<(String, bool)> = items
                        .iter()
                        .map(|(label, binding)| (label.clone(), bound.contains(binding)))
                        .collect();
                    if shown.is_empty() {
                        return 1;
                    }
                    if let Some(at) = rules_popup(hdlg, ID_R_APPLYTO, &shown) {
                        let binding = items[at].1.clone();
                        crate::rules_apply(owner, |editor| editor.toggle_binding(&binding));
                        rules_show_set(hdlg);
                    }
                    1
                }
                (ID_R_MOVETO, BN_CLICKED) => {
                    let (names, current) = crate::rules_read(|editor| {
                        (
                            editor
                                .set_names()
                                .iter()
                                .map(|s| (*s).to_owned())
                                .collect::<Vec<_>>(),
                            editor.current_set(),
                        )
                    })
                    .unwrap_or_default();
                    let shown: Vec<(String, bool)> = names
                        .iter()
                        .enumerate()
                        .map(|(i, name)| (name.clone(), i == current))
                        .collect();
                    if let Some(at) = rules_popup(hdlg, ID_R_MOVETO, &shown) {
                        crate::rules_apply(owner, |editor| editor.move_rule_to(at));
                        let keep = crate::rules_read(|editor| editor.selected());
                        rules_refresh(hdlg, keep);
                    }
                    1
                }
                (ID_R_ADD, BN_CLICKED) => {
                    crate::rules_apply(owner, |editor| editor.add_rule());
                    let at = crate::rules_read(|editor| editor.selected());
                    rules_refresh(hdlg, at);
                    unsafe {
                        let _ =
                            SetFocus(GetDlgItem(hdlg, i32::from(ID_R_PATTERN)).unwrap_or_default());
                    }
                    1
                }
                (ID_R_REMOVE, BN_CLICKED) => {
                    crate::rules_apply(owner, |editor| editor.remove_rule());
                    let at = crate::rules_read(|editor| editor.selected());
                    rules_refresh(hdlg, at);
                    1
                }
                (ID_R_UP | ID_R_DOWN, BN_CLICKED) => {
                    let delta = if id == ID_R_UP { -1 } else { 1 };
                    crate::rules_apply(owner, |editor| editor.move_row(delta));
                    let at = crate::rules_read(|editor| editor.selected());
                    rules_refresh(hdlg, at);
                    1
                }
                (ID_R_FGPICK, BN_CLICKED) => {
                    rules_pick_colour(hdlg, state, Cell::Fg);
                    1
                }
                (ID_R_BGPICK, BN_CLICKED) => {
                    rules_pick_colour(hdlg, state, Cell::Bg);
                    1
                }
                (ID_R_SAVE, _) => {
                    crate::rules_save(owner);
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    1
                }
                (IDCANCEL, _) => {
                    // **`EndDialog`, not `DestroyWindow`.** The box is modal since 2026-09-09, and
                    // a modal dialog destroyed out from under its own loop leaves that loop running
                    // and the owner disabled  14 an application that looks hung. Caught by driving
                    // it: Cancel destroyed the window and the main window never came back.
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    1
                }
                _ => 0,
            }
        }
        WM_CLOSE => {
            unsafe {
                let _ = EndDialog(hdlg, 0);
            }
            1
        }
        WM_NCDESTROY => {
            if let Some(state) = rules_state(hdlg) {
                let owner = state.owner;
                // The swatch brushes are ours and go with the window that showed them.
                for brush in state.swatch.iter_mut().filter_map(Option::take) {
                    unsafe {
                        let _ = windows::Win32::Graphics::Gdi::DeleteObject(
                            windows::Win32::Graphics::Gdi::HGDIOBJ(brush.0),
                        );
                    }
                }
                crate::rules_dialog_closed(hdlg, owner);
                let raw = unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) };
                unsafe {
                    SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), 0);
                }
                drop(unsafe { Box::from_raw(raw as *mut RulesState) });
            }
            0
        }
        _ => 0,
    }
}

/// Rewrites the list rows without touching the fields — what an `EN_CHANGE` wants, because the
/// field it came from is being typed into.
///
/// **Rewriting an edit control moves its caret to the start, and that is a defect you can only see
/// by typing two characters.** The first draft called `rules_refresh` here, which repoints every
/// field from the model; typing `(` and then `)` into an empty pattern produced `)(`, because the
/// second keystroke landed at position 0. Define Format's own `EN_CHANGE` arm carries the same
/// warning about its Name box, and this is that warning ignored one file away.
fn rules_relist(hdlg: HWND, keep: Option<usize>) {
    rules_fill_list(hdlg, keep);
}

/// Writes the selected rule's error, or clears the line.
fn rules_say_error(hdlg: HWND) {
    let error = crate::rules_read(|editor| {
        editor
            .rows()
            .get(editor.selected())
            .and_then(|row| row.error.map(one_line))
            .unwrap_or_default()
    })
    .unwrap_or_default();
    let w = wsz(&error);
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_R_ERROR), PCWSTR(w.as_ptr()));
    }
}

/// What the Go to line dialog is asked and what it answers with.
pub struct GoToChoice {
    /// The file's line count, for the label's range and the clamp.
    pub total: u64,
    /// The line chosen, once *Go* has been pressed.
    pub line: Option<u64>,
}

/// The Go to line dialog's layout, pure so the template walk can check it without a window.
fn goto_dialog_items(total: u64) -> Vec<Item> {
    let label = format!("&Line number (1 - {total}):");
    vec![
        Item::new(Class::Static, &label, 0xFFFF, (7, 9, 96, 8), 0),
        Item::new(
            Class::Edit,
            "",
            ID_G_LINE,
            (106, 7, 70, 12),
            WS_BORDER | WS_TABSTOP | ES_NUMBER | ES_AUTOHSCROLL,
        ),
        Item::new(Class::Static, "", ID_G_STATUS, (7, 26, 169, 16), 0),
        Item::new(
            Class::Button,
            "&Go",
            IDOK,
            (66, 46, 50, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (121, 46, 50, 14),
            WS_TABSTOP,
        ),
    ]
}

/// §12's `Ctrl+G` as a dialog of its own, which is what `UI-DESIGN.md` §2.2 asked for with the
/// ellipsis on `Go to line…` — and what the command palette had been standing in for.
pub fn show_goto_dialog(hwnd: HWND, data: &mut GoToChoice) -> bool {
    let t = template("Go to line", 183, 67, &goto_dialog_items(data.total));
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(goto_proc),
            LPARAM(data as *mut GoToChoice as isize),
        )
    };
    data.line.is_some()
}

fn goto_state(hdlg: HWND) -> Option<&'static mut GoToChoice> {
    let at = unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) };
    // Windows sends a control message or two before `WM_INITDIALOG`, so the slot can be empty.
    (at != 0).then(|| unsafe { &mut *(at as *mut GoToChoice) })
}

unsafe extern "system" fn goto_proc(hdlg: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            theme_dialog(hdlg);
            // Focus goes to the box rather than to whichever button Windows would have picked,
            // so the dialog is ready to be typed into. Returning 0 says the focus is already set,
            // and theming above must not disturb that — it is why `theme_dialog` returns nothing.
            unsafe {
                let _ = SetFocus(GetDlgItem(hdlg, i32::from(ID_G_LINE)).unwrap_or_default());
            }
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = (wparam.0 >> 16) as u16;
            let Some(state) = goto_state(hdlg) else {
                return 0;
            };
            match (id, code) {
                (ID_G_LINE, c) if u32::from(c) == EN_CHANGE => {
                    let target = go_to_target(&read_dlg_text(hdlg, ID_G_LINE), state.total);
                    let text = wsz(&go_to_status(target, state.total));
                    unsafe {
                        let _ =
                            SetDlgItemTextW(hdlg, i32::from(ID_G_STATUS), PCWSTR(text.as_ptr()));
                        // *Go* is disabled rather than left to fail: §1.1's "a control that
                        // invites a click it will decline fails 'never lie'".
                        let _ = EnableWindow(
                            GetDlgItem(hdlg, i32::from(IDOK)).unwrap_or_default(),
                            go_to_line_of(target).is_some(),
                        );
                    }
                    1
                }
                (IDOK, _) => {
                    let target = go_to_target(&read_dlg_text(hdlg, ID_G_LINE), state.total);
                    if let Some(line) = go_to_line_of(target) {
                        state.line = Some(line);
                        unsafe {
                            let _ = EndDialog(hdlg, 1);
                        }
                    }
                    1
                }
                (IDCANCEL, _) => {
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    1
                }
                _ => 0,
            }
        }
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), 0);
            }
            0
        }
        _ => 0,
    }
}

/// One structured choice in the Filter dialog, composed into the §7.2 expression the model
/// actually runs — the dialog is a friendly editor over the grammar, never a second language,
/// so everything it writes can be hand-edited, saved, or passed as `--filter=`.
///
/// `column: None` is "Any column": the whole-record search, where regex and case have meaning.
/// Scoped to a column, the grammar's own forms carry the case rules (`like` and the functions are
/// case-insensitive by definition).
pub fn compose_filter(
    column: Option<&str>,
    op: usize,
    value: &str,
    regex: bool,
    match_case: bool,
) -> String {
    let value = value.trim();
    let Some(column) = column else {
        // **The three column-only operators have no whole-record meaning**, and the dialog does
        // not offer them there; asked anyway, there is no expression to write.
        if op >= 10 {
            return String::new();
        }
        // **The whole-record case is `filter::phrase_source`**, which is the same decision the
        // Filters dialog's own `Regular expression` and `Match case` boxes make — and it is in the
        // model so that the reading beside it, `phrase_of`, is the exact inverse of one function
        // rather than the approximate inverse of two.
        return tailhawk_core::filter::phrase_source(value, regex, match_case);
    };
    // A column value: numbers and severity-looking names ride bare (severity banding needs the
    // bare name), anything else is quoted.
    let form = |value: &str| {
        let bare = value.parse::<f64>().is_ok()
            || matches!(
                value.to_ascii_lowercase().as_str(),
                "trace" | "debug" | "info" | "information" | "warn" | "warning" | "error" | "fatal"
            );
        if bare {
            value.to_owned()
        } else {
            format!("\"{}\"", value.replace('"', ""))
        }
    };
    let formed = form(value);
    match op {
        // **One of: a comma list in the value field, each entry formed as a value is.** The
        // grammar's own `in`, which was a thing to know and type; the dialog writes it. Nothing
        // typed is no expression yet, since `in []` is not one the grammar accepts.
        10 => {
            let items: Vec<String> = split_list(value).iter().map(|v| form(v)).collect();
            if items.is_empty() {
                return String::new();
            }
            format!("{column} in [{}]", items.join(", "))
        }
        11 => format!("{column} = \"\""),
        12 => format!("{column} != \"\""),
        0 => format!("contains({column}, {formed})"),
        1 => format!("{column} = {formed}"),
        2 => format!("{column} != {formed}"),
        3 => format!("{column} < {formed}"),
        4 => format!("{column} <= {formed}"),
        5 => format!("{column} > {formed}"),
        6 => format!("{column} >= {formed}"),
        7 => format!("{column} like {formed}"),
        8 => format!("startsWith({column}, {formed})"),
        _ => format!("endsWith({column}, {formed})"),
    }
}

fn combo_fill(hdlg: HWND, id: u16, entries: &[String], selected: usize) {
    // **Filling is replacing, and this used to append.** Every caller until the guided setup filled
    // once at `WM_INITDIALOG`, so the missing reset never showed. `setup_draw` fills on *every*
    // draw of its sign-in page, which grew the mode list by three entries per draw — and because
    // `combo_selected` clamps a position past the end, picking one of the duplicate rows silently
    // became `Mode::Open`: a reader who chose a browser sign-in got a source with no
    // authentication at all. Found by review on 2026-10-22.
    unsafe {
        SendDlgItemMessageW(hdlg, i32::from(id), CB_RESETCONTENT, WPARAM(0), LPARAM(0));
    }
    for entry in entries {
        let text = wsz(entry);
        unsafe {
            SendDlgItemMessageW(
                hdlg,
                i32::from(id),
                CB_ADDSTRING,
                WPARAM(0),
                LPARAM(text.as_ptr() as isize),
            );
        }
    }
    unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(id),
            CB_SETCURSEL,
            WPARAM(selected),
            LPARAM(0),
        );
    }
}

fn combo_selected(hdlg: HWND, id: u16, len: usize) -> Option<usize> {
    let at =
        unsafe { SendDlgItemMessageW(hdlg, i32::from(id), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0 };
    (at >= 0).then(|| (at as usize).min(len.saturating_sub(1)))
}

unsafe extern "system" fn prefs_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            // SAFETY: `lparam` is the pointer `show_prefs` passed, to a `PrefsChoice` that
            // outlives the modal loop this proc runs inside.
            let data = unsafe { &mut *(lparam.0 as *mut PrefsChoice) };
            combo_fill(hdlg, ID_THEME, &data.themes, data.theme);
            combo_fill(hdlg, ID_FACE, &data.faces, data.face);
            unsafe {
                let _ = SetDlgItemInt(hdlg, i32::from(ID_SIZE), u32::from(data.size), false);
            }
            1
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            match id {
                IDOK => {
                    // SAFETY: the pointer stashed at `WM_INITDIALOG`, same lifetime argument.
                    let data = unsafe {
                        &mut *(GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER))
                            as *mut PrefsChoice)
                    };
                    if let Some(at) = combo_selected(hdlg, ID_THEME, data.themes.len()) {
                        data.theme = at;
                    }
                    if let Some(at) = combo_selected(hdlg, ID_FACE, data.faces.len()) {
                        data.face = at;
                    }
                    // The translated flag tells an emptied field apart from a typed zero; a user
                    // who cleared the box to retype and hit OK keeps the size they had, rather
                    // than being handed the smallest font the clamp allows.
                    let mut typed = windows::Win32::Foundation::BOOL(0);
                    let size =
                        unsafe { GetDlgItemInt(hdlg, i32::from(ID_SIZE), Some(&mut typed), false) };
                    if typed.as_bool() {
                        data.size = size
                            .clamp(u32::from(prefs::MIN_SIZE), u32::from(prefs::MAX_SIZE))
                            as u16;
                    }
                    data.accepted = true;
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    1
                }
                IDCANCEL => {
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    1
                }
                _ => 0,
            }
        }
        _ => 0,
    }
}

unsafe extern "system" fn keymap_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            0
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            // One stop, past the widest keystroke column, in dialog units.
            let stop: u32 = 78;
            unsafe {
                SendDlgItemMessageW(
                    hdlg,
                    i32::from(ID_MAP),
                    EM_SETTABSTOPS,
                    WPARAM(1),
                    LPARAM(std::ptr::addr_of!(stop) as isize),
                );
            }
            // SAFETY: `lparam` is the `&String` `show_keymap` passed, alive for the modal loop.
            let text = wsz(unsafe { &*(lparam.0 as *const String) });
            unsafe {
                let _ = SetDlgItemTextW(hdlg, i32::from(ID_MAP), PCWSTR(text.as_ptr()));
            }
            1
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            if id == IDOK || id == IDCANCEL {
                unsafe {
                    let _ = EndDialog(hdlg, 0);
                }
                return 1;
            }
            0
        }
        _ => 0,
    }
}

const CBS_DROPDOWNLIST: u32 = 0x0003;
pub const WS_VSCROLL: u32 = 0x0020_0000;
pub const WS_HSCROLL: u32 = 0x0010_0000;
pub const WS_TABSTOP: u32 = 0x0001_0000;
pub const WS_BORDER: u32 = 0x0080_0000;
const ES_NUMBER: u32 = 0x2000;
pub const ES_MULTILINE: u32 = 0x0004;
pub const ES_READONLY: u32 = 0x0800;
const ES_AUTOHSCROLL: u32 = 0x0080;
/// **The secret box shows dots, not the secret.** A credential on screen is a credential in every
/// screen share and over every shoulder, and this is the one field in the product that carries one.
const ES_PASSWORD: u32 = 0x0020;
const BS_DEFPUSHBUTTON: u32 = 0x0001;
const BS_AUTOCHECKBOX: u32 = 0x0003;
const EN_CHANGE: u32 = 0x0300;
/// An edit box losing the keyboard — when the sign-in URL is offered from the token URL.
///
/// **Not `EN_CHANGE`, deliberately.** A suggestion written on every keystroke is wrong for the
/// whole time the reader is still typing: `…/connect/token` matches part-way through typing
/// `…/connect/tokens`, so the sign-in field would be filled from a URL the reader had not finished
/// writing and then left holding a stale guess. Waiting for the field to be done with means the
/// suggestion is made once, from what they actually typed.
///
/// **The value was checked, not recalled** — `windows-0.58.0` defines `EN_KILLFOCUS` as `512`,
/// which is this. §5 of `CLEANROOM.md` records two cases of a from-memory constant being
/// plausible, confident and wrong; it is spelled out here rather than imported only to match
/// `EN_CHANGE` directly above, and both could come from the crate instead.
const EN_KILLFOCUS: u32 = 0x0200;
/// A button's click notification.
///
/// **Spelled out here because the absence of it was silent.** Written as a bare name in a `match`
/// pattern, an identifier Rust cannot resolve to a constant becomes a fresh *binding* that matches
/// anything — so `(ID_R_ADD, BN_CLICKED)` would have fired on every notification that control
/// sends, not only a click. The compiler said so as "unused variable: `BN_CLICKED`", which is an
/// easy warning to read past.
const BN_CLICKED: u32 = 0;
const CBN_SELCHANGE: u32 = 1;
const CBN_EDITCHANGE: u32 = 5;
/// A box taking the focus, which is what moves the source editor's help line.
const EN_SETFOCUS: u32 = 0x0100;
const CBN_SETFOCUS: u32 = 3;
const EM_GETSEL: u32 = 0x00B0;
const EM_SETSEL: u32 = 0x00B1;

/// Custom draw, which is how a standard list view is asked to paint one cell in chosen colours.
///
/// **Chosen over drawing the swatch ourselves**, which the owner's settled direction rules out
/// anyway: this is the control's own published mechanism, so the row keeps its real selection
/// highlight, its themed grid lines and its focus rectangle, and Tailhawk supplies two colours
/// rather than a paint routine.
///
/// The stages are a conversation: answer `CDDS_PREPAINT` with "tell me about items", answer
/// `CDDS_ITEMPREPAINT` with "tell me about subitems", and only then does the cell arrive.
const NM_CUSTOMDRAW: u32 = (-12_i32) as u32;
const CDDS_PREPAINT: u32 = 0x0000_0001;
const CDDS_ITEMPREPAINT: u32 = 0x0001_0001;
const CDDS_SUBITEM: u32 = 0x0002_0000;
const CDIS_SELECTED: u32 = 0x0000_0001;
const CDIS_FOCUS: u32 = 0x0000_0010;
const CDRF_DODEFAULT: isize = 0x0000_0000;
const CDRF_NEWFONT: isize = 0x0000_0002;
const CDRF_NOTIFYITEMDRAW: isize = 0x0000_0020;
/// The same value as [`CDRF_NOTIFYITEMDRAW`] — comctl32 reuses the bit, and which one it means
/// depends on the stage that is being answered. Named separately because the two readings are not
/// the same instruction and a reader should not have to know that.
const CDRF_NOTIFYSUBITEMDRAW: isize = 0x0000_0020;

/// `DWLP_MSGRESULT` — where a dialog procedure leaves the value a window procedure would return.
///
/// **A dialog procedure's own return value means "did I handle this", not "here is the answer".**
/// Returning `CDRF_NOTIFYSUBITEMDRAW` from the proc would be read as a plain `TRUE` and the custom
/// draw would never reach the subitem stage — the classic way this feature is written once and
/// quietly does nothing.
const DWLP_MSGRESULT: i32 = 0;

/// The list-view styles and messages the Define Format dialog uses. The `windows` crate types the
/// structures; these are the plain integers beside them.
pub const LVS_REPORT: u32 = 0x0001;
pub const LVS_SINGLESEL: u32 = 0x0004;
pub const LVS_SHOWSELALWAYS: u32 = 0x0008;
pub const LVS_EX_FULLROWSELECT: u32 = 0x0020;
pub const LVS_EX_CHECKBOXES: u32 = 0x0004;
const LVM_FIRST: u32 = 0x1000;
const LVM_DELETEALLITEMS: u32 = LVM_FIRST + 9;
const LVM_GETNEXTITEM: u32 = LVM_FIRST + 12;
const LVM_DELETECOLUMN: u32 = LVM_FIRST + 28;
const LVM_SETITEMSTATE: u32 = LVM_FIRST + 43;
const LVM_SETEXTENDEDLISTVIEWSTYLE: u32 = LVM_FIRST + 54;
const LVM_INSERTITEMW: u32 = LVM_FIRST + 77;
const LVM_INSERTCOLUMNW: u32 = LVM_FIRST + 97;
const LVM_SETITEMTEXTW: u32 = LVM_FIRST + 116;
const LVNI_SELECTED: u32 = 0x0002;
const LVIS_FOCUSED: u32 = 0x0001;
const LVIS_SELECTED: u32 = 0x0002;
/// `LVN_FIRST - 1`, and `LVN_FIRST` is `-100` — so this is the wrapped `u32` Windows sends.
const LVN_ITEMCHANGED: u32 = (-101_i32) as u32;
/// `NM_FIRST - 3`. **Declared, not matched as a binding** — an undeclared name in a match arm is a
/// pattern that captures, so `NM_DBLCLK => …` without this would have answered *every*
/// notification the list sends and sent the reader into the editor on a single click.
const NM_DBLCLK: u32 = (-3_i32) as u32;

/// §2.2's Preferences as a modal dialog: theme and font in drop-down lists, the size in a numeric
/// field, OK and Cancel. Returns whether OK was chosen; `data` then carries the selections.
pub fn show_prefs(hwnd: HWND, data: &mut PrefsChoice) -> bool {
    let items = [
        Item::new(Class::Static, "&Theme:", 0xFFFF, (7, 9, 44, 8), 0),
        Item::new(
            Class::ComboBox,
            "",
            ID_THEME,
            (58, 7, 152, 60),
            CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP,
        ),
        Item::new(Class::Static, "&Font:", 0xFFFF, (7, 27, 44, 8), 0),
        Item::new(
            Class::ComboBox,
            "",
            ID_FACE,
            (58, 25, 152, 90),
            CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP,
        ),
        Item::new(Class::Static, "&Size:", 0xFFFF, (7, 45, 44, 8), 0),
        Item::new(
            Class::Edit,
            "",
            ID_SIZE,
            (58, 43, 32, 12),
            WS_BORDER | WS_TABSTOP | ES_NUMBER,
        ),
        Item::new(
            Class::Button,
            "OK",
            IDOK,
            (105, 65, 50, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (160, 65, 50, 14),
            WS_TABSTOP,
        ),
    ];
    let t = template("Preferences", 217, 86, &items);
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(prefs_proc),
            LPARAM(data as *mut PrefsChoice as isize),
        )
    };
    data.accepted
}

/// §2.2's Keyboard map as a modal dialog: the generated map in a read-only, scrollable,
/// copyable edit control, and a Close button. The content arrives already flattened by
/// [`keymap_text`], which is where its shape is tested.
pub fn show_keymap(hwnd: HWND, text: &String) {
    let items = [
        Item::new(
            Class::Edit,
            "",
            ID_MAP,
            (7, 7, 266, 168),
            WS_BORDER | WS_VSCROLL | WS_TABSTOP | ES_MULTILINE | ES_READONLY,
        ),
        Item::new(
            Class::Button,
            "Close",
            IDOK,
            (230, 181, 50, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
    ];
    let t = template("Keyboard map", 287, 202, &items);
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(keymap_proc),
            LPARAM(text as *const String as isize),
        )
    };
}

/// What the Find dialog asked for, read at the moment Find Next or Find Previous was pressed.
pub struct FindRequest {
    pub query: String,
    pub match_case: bool,
    pub regex: bool,
    pub whole_word: bool,
    pub wrap: bool,
    pub forwards: bool,
}

/// What seeds the dialog when it opens: the last request, or — the manual `Default` — nothing,
/// with Wrap around on, because a search that silently stops at the bottom of a log being read
/// from the middle is the surprising one.
#[derive(Clone)]
pub struct FindSeed {
    pub query: String,
    pub match_case: bool,
    pub regex: bool,
    pub whole_word: bool,
    pub wrap: bool,
}

impl Default for FindSeed {
    fn default() -> Self {
        Self {
            query: String::new(),
            match_case: false,
            regex: false,
            whole_word: false,
            wrap: true,
        }
    }
}

fn read_find_request(hdlg: HWND, forwards: bool) -> FindRequest {
    let mut buf = [0u16; 1024];
    let len = unsafe { GetDlgItemTextW(hdlg, i32::from(ID_FIND_WHAT), &mut buf) } as usize;
    let query = String::from_utf16_lossy(&buf[..len.min(buf.len())]);
    let checked = |id: u16| unsafe {
        SendDlgItemMessageW(hdlg, i32::from(id), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
    };
    FindRequest {
        query,
        match_case: checked(ID_MATCH_CASE),
        regex: checked(ID_REGEX),
        whole_word: checked(ID_FIND_WHOLE),
        wrap: checked(ID_FIND_WRAP),
        forwards,
    }
}

/// The dialog's live count line — `41 matches so far`, `no matches`, a refused pattern — pushed
/// by the shell as the streaming pass reports. Free text on a static control; the dialog decides
/// nothing about it.
pub fn set_find_status(hdlg: HWND, text: &str) {
    let text = wsz(text);
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_FIND_STATUS), PCWSTR(text.as_ptr()));
    }
}

unsafe extern "system" fn find_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    _lparam: LPARAM,
) -> isize {
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            1
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as u16;
            match id {
                IDOK => {
                    crate::find_requested(hdlg, read_find_request(hdlg, true));
                    1
                }
                ID_FIND_PREV => {
                    crate::find_requested(hdlg, read_find_request(hdlg, false));
                    1
                }
                IDCANCEL => {
                    unsafe {
                        let _ = DestroyWindow(hdlg);
                    }
                    1
                }
                _ => 0,
            }
        }
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            crate::find_dialog_closed(hdlg);
            0
        }
        _ => 0,
    }
}

/// A second `Ctrl+F` while the dialog is up: bring it forward with the query selected, ready to
/// be retyped — the standard dialog's own behaviour rather than stacking a twin.
pub fn focus_find(hdlg: HWND) {
    /// `CB_SETEDITSEL` — the combo's own select-a-range; `EM_SETSEL` does not reach the edit
    /// inside it. Start in the low word, end in the high; `0xFFFF` as the end selects to the end.
    const CB_SETEDITSEL: u32 = 0x0142;
    unsafe {
        if let Ok(combo) = GetDlgItem(hdlg, i32::from(ID_FIND_WHAT)) {
            let _ = SetFocus(combo);
        }
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_FIND_WHAT),
            CB_SETEDITSEL,
            WPARAM(0),
            LPARAM(0xFFFF_0000u32 as isize),
        );
    }
}

/// §2.1 as resettled: the classic Find dialog, **modeless** as the standard one is — the document
/// scrolls, tails and follows underneath it, and Esc or Cancel dismisses it. The owner's message
/// loop pumps it through `IsDialogMessageW`; pressing Enter is Find Next, the default button.
///
/// Seeded with the last search so reopening continues rather than restarts — `query` arrives in
/// the form the user typed, not the escaped form the engine was handed.
pub fn create_find_dialog(owner: HWND, seed: &FindSeed, history: &[String]) -> HWND {
    const CBS_DROPDOWN: u32 = 0x0002;
    const CBS_AUTOHSCROLL: u32 = 0x0040;
    let items = [
        Item::new(Class::Static, "Fi&nd what:", 0xFFFF, (7, 9, 40, 8), 0),
        // A drop-down combo rather than an edit: the history rides in it, which is how the
        // standard Find remembers what was searched.
        Item::new(
            Class::ComboBox,
            "",
            ID_FIND_WHAT,
            (50, 7, 150, 64),
            CBS_DROPDOWN | CBS_AUTOHSCROLL | WS_VSCROLL | WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "Match &case",
            ID_MATCH_CASE,
            (50, 26, 90, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        ),
        Item::new(
            Class::Button,
            "Match &whole word only",
            ID_FIND_WHOLE,
            (50, 38, 100, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        ),
        Item::new(
            Class::Button,
            "Regular e&xpression",
            ID_REGEX,
            (50, 50, 90, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        ),
        Item::new(
            Class::Button,
            "W&rap around",
            ID_FIND_WRAP,
            (50, 62, 90, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        ),
        Item::new(Class::Static, "", ID_FIND_STATUS, (7, 80, 196, 8), 0),
        Item::new(
            Class::Button,
            "&Find Next",
            IDOK,
            (210, 7, 60, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Find &Previous",
            ID_FIND_PREV,
            (210, 25, 60, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (210, 43, 60, 14),
            WS_TABSTOP,
        ),
    ];
    let t = template("Find", 277, 94, &items);
    let created = unsafe {
        CreateDialogIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            owner,
            Some(find_proc),
            LPARAM(0),
        )
    };
    let Ok(hdlg) = created else {
        return HWND::default();
    };
    unsafe {
        for query in history {
            let text = wsz(query);
            SendDlgItemMessageW(
                hdlg,
                i32::from(ID_FIND_WHAT),
                CB_ADDSTRING,
                WPARAM(0),
                LPARAM(text.as_ptr() as isize),
            );
        }
        let text = wsz(&seed.query);
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_FIND_WHAT), PCWSTR(text.as_ptr()));
        let check = |id: u16, on: bool| {
            SendDlgItemMessageW(
                hdlg,
                i32::from(id),
                BM_SETCHECK,
                WPARAM(usize::from(on)),
                LPARAM(0),
            );
        };
        check(ID_MATCH_CASE, seed.match_case);
        check(ID_REGEX, seed.regex);
        check(ID_FIND_WHOLE, seed.whole_word);
        check(ID_FIND_WRAP, seed.wrap);
        let _ = ShowWindow(hdlg, SW_SHOW);
    }
    // Focus lands in the box with the old query selected, so typing replaces it — the standard
    // dialog's own behaviour.
    focus_find(hdlg);
    hdlg
}

/// What the Filter dialog edits, in and out. `expression` seeds the box when editing an existing
/// filter and carries the accepted §7.2 text back; `manual` records that the box is authoritative
/// (an edit, or the user typed into it) until a structured control is touched again.
/// One column the Filter dialog can scope to: what the list shows, and what the expression says.
///
/// **They are two different strings for a JSON or W3C file, and the owner asked for the readable
/// one, 2026-09-22: "Fiter surfaces should show friendly names."** A Loki window is spilled as
/// Serilog CLEF (`LOKI.md` §4), so its fields are `@t`, `@l` and `@m` — which a filter has to be
/// written against, and which the list used to show. `9eb7217` gave the *header* the readable
/// name; this gives it to the dialog without letting it reach the expression.
///
/// **A filter written as `Timestamp:` against a field named `@t` matches nothing**, which is why
/// `HeaderColumn` keeps the pair apart and why this does too. [`scope_name`] is the one place that
/// chooses between them, so the choice can be tested without a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FilterColumn {
    /// What the scope list shows — the heading a reader sees in the grid.
    pub label: String,
    /// What an expression is written against — the file's own spelling.
    pub name: String,
}

/// The field an expression should name, for the scope combo's current selection.
///
/// **Pure, and separate, because the mistake it prevents compiles.** Item 0 of the combo is "any
/// column", so a selection is `1 + index`; reading `label` here instead of `name` builds a filter
/// against a field no file has, and the view empties with nothing to say why. Nothing in the
/// dialog's own code path can be tested — it reads live controls — so the decision is lifted out
/// to where it can be.
pub fn scope_name(columns: &[FilterColumn], selected: i32) -> Option<&str> {
    if selected <= 0 {
        return None;
    }
    columns
        .get(selected as usize - 1)
        .map(|column| column.name.as_str())
}

pub struct FilterEdit {
    pub columns: Vec<FilterColumn>,
    pub include: bool,
    /// A column to open pre-scoped to — the header's "Filter on this column…" route.
    pub scope: Option<String>,
    pub expression: String,
    pub manual: bool,
    pub accepted: bool,
}

/// The validation line: the model's own answer to the expression as it stands, plus §7.2's
/// unknown-column warning checked against the live format's columns.
fn filter_status(expression: &str, include: bool, columns: &[FilterColumn]) -> String {
    use tailhawk_core::filter::{Chip, Field, Polarity};
    let expression = expression.trim();
    if expression.is_empty() {
        return "Type a filter, or build one above.".to_owned();
    }
    let polarity = if include {
        Polarity::Include
    } else {
        Polarity::Exclude
    };
    match Chip::parse(expression, polarity) {
        Err(e) => format!("Not a valid filter: {e}"),
        Ok(chip) => {
            for field in chip.predicate.fields() {
                if let Field::Attribute(name) = field {
                    // Against the name, never the label: the expression names a field as the file
                    // spells it, so a warning about an unknown column must ask the same question.
                    if !columns.iter().any(|c| c.name.eq_ignore_ascii_case(name)) {
                        return format!(
                            "Warning: this format has no column named \"{name}\" — an include \
                             with it matches nothing."
                        );
                    }
                }
            }
            "OK.".to_owned()
        }
    }
}

fn read_dlg_text(hdlg: HWND, id: u16) -> String {
    let mut buf = [0u16; 1024];
    let len = unsafe { GetDlgItemTextW(hdlg, i32::from(id), &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..len.min(buf.len())])
}

struct FilterState {
    edit: *mut FilterEdit,
    busy: bool,
}

/// Fills the operator combo for the scope in force: every operator over a column, the first
/// [`FILTER_OPS_ANY`] over the whole record, where *is one of* and the two empties have no
/// meaning. The operator chosen stays chosen where it still exists.
unsafe fn filter_fill_ops(hdlg: HWND) {
    let scope = unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_F_SCOPE),
            CB_GETCURSEL,
            WPARAM(0),
            LPARAM(0),
        )
        .0
    };
    let chosen = unsafe {
        SendDlgItemMessageW(hdlg, i32::from(ID_F_OP), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0
    };
    let offered = if scope <= 0 {
        &FILTER_OPS[..FILTER_OPS_ANY]
    } else {
        FILTER_OPS
    };
    let keep = usize::try_from(chosen)
        .unwrap_or(0)
        .min(offered.len().saturating_sub(1));
    unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_F_OP),
            CB_RESETCONTENT,
            WPARAM(0),
            LPARAM(0),
        );
        for op in offered {
            let text = wsz(op);
            SendDlgItemMessageW(
                hdlg,
                i32::from(ID_F_OP),
                CB_ADDSTRING,
                WPARAM(0),
                LPARAM(text.as_ptr() as isize),
            );
        }
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_F_OP),
            CB_SETCURSEL,
            WPARAM(keep),
            LPARAM(0),
        );
    }
}

/// Fills the value combo with the values the chosen column carries, most frequent first — and
/// keeps whatever was typed, since `CB_RESETCONTENT` empties the box too. Under `busy`, because
/// emptying and refilling the box must not read back as typing.
unsafe fn filter_fill_values(hdlg: HWND, state: &mut FilterState) {
    let edit = unsafe { &*state.edit };
    let scope = unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_F_SCOPE),
            CB_GETCURSEL,
            WPARAM(0),
            LPARAM(0),
        )
        .0
    };
    let typed = read_dlg_text(hdlg, ID_F_VALUE);
    let counted = scope_name(&edit.columns, scope as i32)
        .map(crate::filters_values)
        .unwrap_or_default();
    state.busy = true;
    unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_F_VALUE),
            CB_RESETCONTENT,
            WPARAM(0),
            LPARAM(0),
        );
        for (value, _) in &counted {
            let text = wsz(value);
            SendDlgItemMessageW(
                hdlg,
                i32::from(ID_F_VALUE),
                CB_ADDSTRING,
                WPARAM(0),
                LPARAM(text.as_ptr() as isize),
            );
        }
        let text = wsz(&typed);
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_F_VALUE), PCWSTR(text.as_ptr()));
    }
    state.busy = false;
}

unsafe fn filter_recompose(hdlg: HWND, state: &mut FilterState) {
    let edit = unsafe { &mut *state.edit };
    let scope = unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_F_SCOPE),
            CB_GETCURSEL,
            WPARAM(0),
            LPARAM(0),
        )
        .0
    };
    let op = unsafe {
        SendDlgItemMessageW(hdlg, i32::from(ID_F_OP), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0
    };
    let checked = |id: u16| unsafe {
        SendDlgItemMessageW(hdlg, i32::from(id), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
    };
    let value = read_dlg_text(hdlg, ID_F_VALUE);
    let column = scope_name(&edit.columns, scope as i32);
    let op = op.max(0) as usize;
    let regex = checked(ID_F_REGEX);
    let template = usize::try_from(unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_F_TEMPLATE),
            CB_GETCURSEL,
            WPARAM(0),
            LPARAM(0),
        )
        .0
    })
    .unwrap_or(0);
    unsafe { filter_enable(hdlg, state) };
    let value = composer_value(column, regex, template, &value);
    let expression = compose_filter(column, op, &value, regex, checked(ID_F_CASE));
    state.busy = true;
    let text = wsz(&expression);
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_F_EXPR), PCWSTR(text.as_ptr()));
    }
    state.busy = false;
    unsafe { filter_validate(hdlg, state) };
}

/// Applies [`composer_enabling`] to the three helpers. Called by the recompose and by the
/// check-box arm in both of its branches, so ticking *Regular expression* while hand-editing an
/// expression lights the Template row without the recompose that would overwrite the edit.
unsafe fn filter_enable(hdlg: HWND, state: &FilterState) {
    let edit = unsafe { &*state.edit };
    let item = |id: u16| unsafe {
        SendDlgItemMessageW(hdlg, i32::from(id), CB_GETCURSEL, WPARAM(0), LPARAM(0)).0
    };
    let checked = |id: u16| unsafe {
        SendDlgItemMessageW(hdlg, i32::from(id), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
    };
    let (value, template, quote) = composer_enabling(
        scope_name(&edit.columns, item(ID_F_SCOPE) as i32).is_none(),
        checked(ID_F_REGEX),
        usize::try_from(item(ID_F_OP)).unwrap_or(0),
        usize::try_from(item(ID_F_TEMPLATE)).unwrap_or(0),
        &read_dlg_text(hdlg, ID_F_VALUE),
    );
    for (id, on) in [
        (ID_F_VALUE, value),
        (ID_F_TEMPLATE, template),
        (ID_F_QUOTE, quote),
    ] {
        unsafe {
            let _ = EnableWindow(GetDlgItem(hdlg, i32::from(id)).unwrap_or_default(), on);
        }
    }
}

unsafe fn filter_validate(hdlg: HWND, state: &FilterState) {
    let edit = unsafe { &*state.edit };
    let checked = |id: u16| unsafe {
        SendDlgItemMessageW(hdlg, i32::from(id), BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
    };
    let status = filter_status(
        &read_dlg_text(hdlg, ID_F_EXPR),
        checked(ID_F_INCLUDE),
        &edit.columns,
    );
    let text = wsz(&status);
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_F_STATUS), PCWSTR(text.as_ptr()));
    }
}

unsafe extern "system" fn filter_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            // The per-dialog state rides in a leaked box freed at WM_DESTROY; DWLP_USER carries
            // it, exactly as the other dialogs carry theirs.
            let edit = lparam.0 as *mut FilterEdit;
            let state = Box::into_raw(Box::new(FilterState { edit, busy: false }));
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), state as isize);
                let data = &*edit;
                let any = wsz("(any column)");
                SendDlgItemMessageW(
                    hdlg,
                    i32::from(ID_F_SCOPE),
                    CB_ADDSTRING,
                    WPARAM(0),
                    LPARAM(any.as_ptr() as isize),
                );
                for column in &data.columns {
                    // **The label, not the name** — the heading the reader sees in the grid. What
                    // an expression is written against is `name`, and `scope_name` is the only
                    // thing that reads it.
                    let text = wsz(&column.label);
                    SendDlgItemMessageW(
                        hdlg,
                        i32::from(ID_F_SCOPE),
                        CB_ADDSTRING,
                        WPARAM(0),
                        LPARAM(text.as_ptr() as isize),
                    );
                }
                SendDlgItemMessageW(
                    hdlg,
                    i32::from(ID_F_SCOPE),
                    CB_SETCURSEL,
                    WPARAM(0),
                    LPARAM(0),
                );
                let radio = if data.include {
                    ID_F_INCLUDE
                } else {
                    ID_F_EXCLUDE
                };
                SendDlgItemMessageW(hdlg, i32::from(radio), BM_SETCHECK, WPARAM(1), LPARAM(0));
                if let Some(scope) = data.scope.as_deref() {
                    if let Some(at) = data
                        .columns
                        .iter()
                        // Against the name: the seed is the column as the file spells it, which
                        // is what "Filter on this column…" carried before the list was readable.
                        .position(|c| c.name.eq_ignore_ascii_case(scope))
                    {
                        SendDlgItemMessageW(
                            hdlg,
                            i32::from(ID_F_SCOPE),
                            CB_SETCURSEL,
                            WPARAM(at + 1),
                            LPARAM(0),
                        );
                    }
                }
                if !data.expression.is_empty() {
                    let text = wsz(&data.expression);
                    let _ = SetDlgItemTextW(hdlg, i32::from(ID_F_EXPR), PCWSTR(text.as_ptr()));
                }
                for name in REGEX_TEMPLATES {
                    let text = wsz(name);
                    SendDlgItemMessageW(
                        hdlg,
                        i32::from(ID_F_TEMPLATE),
                        CB_ADDSTRING,
                        WPARAM(0),
                        LPARAM(text.as_ptr() as isize),
                    );
                }
                SendDlgItemMessageW(
                    hdlg,
                    i32::from(ID_F_TEMPLATE),
                    CB_SETCURSEL,
                    WPARAM(0),
                    LPARAM(0),
                );
                filter_fill_ops(hdlg);
                filter_fill_values(hdlg, &mut *state);
                filter_validate(hdlg, &*state);
                filter_enable(hdlg, &*state);
                // Focus lands in the Value box — typing a filter is what the dialog is for, and
                // the default first-tabstop focus would land on the Include radio instead.
                if let Ok(value) = GetDlgItem(hdlg, i32::from(ID_F_VALUE)) {
                    let _ = SetFocus(value);
                }
            }
            0
        }
        WM_COMMAND => {
            let state = unsafe {
                (GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) as *mut FilterState)
                    .as_mut()
            };
            let Some(state) = state else {
                return 0;
            };
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            match (id, code) {
                (IDOK, _) => {
                    let expression = read_dlg_text(hdlg, ID_F_EXPR);
                    let edit = unsafe { &mut *state.edit };
                    let include = unsafe {
                        SendDlgItemMessageW(
                            hdlg,
                            i32::from(ID_F_INCLUDE),
                            BM_GETCHECK,
                            WPARAM(0),
                            LPARAM(0),
                        )
                        .0 == 1
                    };
                    let polarity = if include {
                        tailhawk_core::filter::Polarity::Include
                    } else {
                        tailhawk_core::filter::Polarity::Exclude
                    };
                    if tailhawk_core::filter::Chip::parse(expression.trim(), polarity).is_err() {
                        // The status line already says why; OK on an invalid filter keeps the
                        // dialog up rather than swallowing the mistake.
                        unsafe { filter_validate(hdlg, state) };
                        return 1;
                    }
                    edit.expression = expression.trim().to_owned();
                    edit.include = include;
                    edit.accepted = true;
                    unsafe {
                        let _ = EndDialog(hdlg, 1);
                    }
                    1
                }
                (IDCANCEL, _) => {
                    unsafe {
                        let _ = EndDialog(hdlg, 0);
                    }
                    1
                }
                (ID_F_EXPR, EN_CHANGE) => {
                    if !state.busy {
                        unsafe { &mut *state.edit }.manual = true;
                        unsafe { filter_validate(hdlg, state) };
                    }
                    1
                }
                (ID_F_VALUE, CBN_EDITCHANGE) => {
                    if !state.busy {
                        unsafe { &mut *state.edit }.manual = false;
                        unsafe { filter_recompose(hdlg, state) };
                    }
                    1
                }
                (ID_F_VALUE, CBN_SELCHANGE) => {
                    // **The box still reads the old text when this arrives**: a combo notifies
                    // the pick first and copies the picked item into its box after. So the
                    // recompose is posted to run once that copy has happened, as the keystroke
                    // it amounts to.
                    unsafe {
                        let _ = PostMessageW(
                            hdlg,
                            WM_COMMAND,
                            WPARAM(((CBN_EDITCHANGE as usize) << 16) | usize::from(ID_F_VALUE)),
                            LPARAM(0),
                        );
                    }
                    1
                }
                (ID_F_SCOPE, CBN_SELCHANGE) => {
                    unsafe { filter_fill_ops(hdlg) };
                    unsafe { filter_fill_values(hdlg, state) };
                    unsafe { &mut *state.edit }.manual = false;
                    unsafe { filter_recompose(hdlg, state) };
                    1
                }
                (ID_F_OP, CBN_SELCHANGE) | (ID_F_TEMPLATE, CBN_SELCHANGE) => {
                    unsafe { &mut *state.edit }.manual = false;
                    unsafe { filter_recompose(hdlg, state) };
                    1
                }
                (ID_F_QUOTE, BN_CLICKED) => {
                    // **Quote text escapes what was typed, in the box the reader typed it in**,
                    // so the value stays theirs to edit and the expression follows as it would
                    // from a keystroke — and the caret goes back where the typing was, at the
                    // end, by the same select-all-then-collapse that the Filters dialog uses.
                    const CB_SETEDITSEL: u32 = 0x0142;
                    let quoted =
                        tailhawk_core::search::Pattern::escape(&read_dlg_text(hdlg, ID_F_VALUE));
                    state.busy = true;
                    let text = wsz(&quoted);
                    unsafe {
                        let _ = SetDlgItemTextW(hdlg, i32::from(ID_F_VALUE), PCWSTR(text.as_ptr()));
                    }
                    state.busy = false;
                    unsafe { &mut *state.edit }.manual = false;
                    unsafe { filter_recompose(hdlg, state) };
                    unsafe {
                        if let Ok(value) = GetDlgItem(hdlg, i32::from(ID_F_VALUE)) {
                            let _ = SetFocus(value);
                        }
                        let combo = i32::from(ID_F_VALUE);
                        SendDlgItemMessageW(
                            hdlg,
                            combo,
                            CB_SETEDITSEL,
                            WPARAM(0),
                            LPARAM(0xFFFF << 16),
                        );
                        SendDlgItemMessageW(hdlg, combo, CB_SETEDITSEL, WPARAM(0), LPARAM(0xFFFF));
                    }
                    1
                }
                (ID_F_REGEX | ID_F_CASE | ID_F_INCLUDE | ID_F_EXCLUDE, 0) => {
                    if !unsafe { &*state.edit }.manual {
                        unsafe { filter_recompose(hdlg, state) };
                    } else {
                        unsafe { filter_enable(hdlg, state) };
                        unsafe { filter_validate(hdlg, state) };
                    }
                    1
                }
                _ => 0,
            }
        }
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            let state = unsafe { GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) }
                as *mut FilterState;
            if !state.is_null() {
                drop(unsafe { Box::from_raw(state) });
            }
            0
        }
        _ => 0,
    }
}

/// The Add / Edit Filter dialog's controls and where they sit, in dialog units — pure, so the
/// one thing a template can get wrong and a test can see is testable.
///
/// **Every labelled field starts at [`F_FIELD_X`] and every full-width one ends at
/// [`F_RIGHT`].** A dialog is read down its left edge, and a control that steps sideways from the
/// one above it reads as a mistake even when nothing is wrong with it — which is precisely what
/// the Expression box did, sitting six units right of the Value box above it because its label is
/// the longest. The label column is sized for the longest label instead, and the fields keep one
/// line.
fn filter_dialog_items() -> Vec<Item> {
    const BS_AUTORADIOBUTTON: u32 = 0x0009;
    const WS_GROUP: u32 = 0x0002_0000;
    const CBS_DROPDOWN: u32 = 0x0002;
    const CBS_AUTOHSCROLL: u32 = 0x0040;
    vec![
        Item::new(
            Class::Button,
            "&Include rows that match",
            ID_F_INCLUDE,
            (7, 7, 100, 10),
            WS_TABSTOP | WS_GROUP | BS_AUTORADIOBUTTON,
        ),
        Item::new(
            Class::Button,
            "E&xclude rows that match",
            ID_F_EXCLUDE,
            (117, 7, 100, 10),
            BS_AUTORADIOBUTTON,
        ),
        Item::new(
            Class::Static,
            "&Column:",
            0xFFFF,
            (F_LABEL_X, 27, F_LABEL_W, 8),
            0,
        ),
        Item::new(
            Class::ComboBox,
            "",
            ID_F_SCOPE,
            (F_FIELD_X, 25, 98, 90),
            CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP | WS_GROUP,
        ),
        Item::new(Class::Static, "&Match:", 0xFFFF, (156, 27, 30, 8), 0),
        Item::new(
            Class::ComboBox,
            "",
            ID_F_OP,
            (188, 25, 104, 90),
            CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP,
        ),
        Item::new(
            Class::Static,
            "&Value:",
            0xFFFF,
            (F_LABEL_X, 45, F_LABEL_W, 8),
            0,
        ),
        // **A combo, not a field: the values the column carries are there to pick from**, most
        // frequent first with their counts, and typing is still typing — the owner's helper of
        // 2026-10-28, "easily pick columns and select operators and possibly values".
        Item::new(
            Class::ComboBox,
            "",
            ID_F_VALUE,
            (F_FIELD_X, 43, F_RIGHT - F_FIELD_X, 110),
            CBS_DROPDOWN | CBS_AUTOHSCROLL | WS_VSCROLL | WS_TABSTOP,
        ),
        Item::new(
            Class::Button,
            "&Regular expression",
            ID_F_REGEX,
            (F_FIELD_X, 61, 84, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        ),
        Item::new(
            Class::Button,
            "Match c&ase",
            ID_F_CASE,
            (138, 61, 58, 10),
            WS_TABSTOP | BS_AUTOCHECKBOX,
        ),
        // **Quote text and a template row, live only over a whole-record regex** — the owner's
        // "build regexes" of 2026-10-28. A template writes the pattern from the words in the
        // value box; Quote text escapes those words where no template is chosen.
        Item::new(
            Class::Button,
            "&Quote text",
            ID_F_QUOTE,
            (F_RIGHT - 50, 59, 50, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Static,
            "&Template:",
            0xFFFF,
            (F_LABEL_X, 81, F_LABEL_W, 8),
            0,
        ),
        Item::new(
            Class::ComboBox,
            "",
            ID_F_TEMPLATE,
            (F_FIELD_X, 79, F_RIGHT - F_FIELD_X, 110),
            CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP,
        ),
        Item::new(
            Class::Static,
            "&Expression:",
            0xFFFF,
            (F_LABEL_X, 97, F_LABEL_W, 8),
            0,
        ),
        Item::new(
            Class::Edit,
            "",
            ID_F_EXPR,
            (F_FIELD_X, 95, F_RIGHT - F_FIELD_X, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        Item::new(
            Class::Static,
            "",
            ID_F_STATUS,
            (F_LABEL_X, 113, F_RIGHT - F_LABEL_X, 18),
            0,
        ),
        Item::new(
            Class::Button,
            "OK",
            IDOK,
            (182, 135, 50, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (242, 135, 50, 14),
            WS_TABSTOP,
        ),
    ]
}

/// The Add / Edit Filter dialog — the powerful surface over §7.2: include/exclude, a column
/// scope with operators, regex and case for whole-record matches, and the expression itself
/// always visible and editable, validated live by the same parser that will run it.
pub fn show_filter_dialog(hwnd: HWND, data: &mut FilterEdit) -> bool {
    let title = if data.expression.is_empty() {
        "Add Filter"
    } else {
        "Edit Filter"
    };
    let t = template(title, 299, 156, &filter_dialog_items());
    unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(filter_proc),
            LPARAM(data as *mut FilterEdit as isize),
        )
    };
    data.accepted
}

/// The Define Format dialog's controls and where they sit, in dialog units — pure, like
/// [`filter_dialog_items`], and held to the same rule: one left edge, one right edge.
///
/// **The shape is §6.2's, not the overlay's.** The example line at the top, the fields under it as
/// a list with its verbs beside it, the pattern the fields compose into, then Test and what Test
/// found. What the overlay expressed as a strip of key hints — `←→ field`, `R role`, `Tab name` —
/// is here what it should have been: a list you click and buttons that say what they do.
fn format_dialog_items() -> Vec<Item> {
    const BS_GROUPBOX: u32 = 0x0007;
    let label =
        |text: &str, at: (i16, i16, i16, i16)| Item::new(Class::Static, text, 0xFFFF, at, 0);
    let button = |text: &str, id: u16, at: (i16, i16, i16, i16)| {
        Item::new(Class::Button, text, id, at, WS_TABSTOP)
    };
    let verb = |text: &str, id: u16, row: i16| {
        button(text, id, (W_BUTTON_X, 44 + row * 17, W_BUTTON_W, 14))
    };
    let list = |id: u16, at: (i16, i16, i16, i16)| {
        Item::new(
            Class::Named("SysListView32"),
            "",
            id,
            at,
            WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        )
    };
    vec![
        label(
            "&Example line — select in it to set a field's bounds:",
            (W_LEFT, 7, 300, 8),
        ),
        Item::new(
            Class::Edit,
            "",
            ID_W_EXAMPLE,
            (W_LEFT, 17, W_RIGHT - W_LEFT, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL | ES_READONLY,
        ),
        label("&Fields:", (W_LEFT, 34, 40, 8)),
        list(ID_W_FIELDS, (W_LEFT, 44, W_BUTTON_X - W_LEFT - 6, 72)),
        verb("Set &bounds from selection", ID_W_BOUNDS, 0),
        verb("S&plit at selection", ID_W_SPLIT, 1),
        verb("&Add from selection", ID_W_ADD, 2),
        verb("&Merge with next", ID_W_MERGE, 3),
        verb("&Remove", ID_W_REMOVE, 4),
        label("R&ole:", (W_LEFT, 124, 22, 8)),
        Item::new(
            Class::ComboBox,
            "",
            ID_W_ROLE,
            (32, 122, 80, 90),
            CBS_DROPDOWNLIST | WS_VSCROLL | WS_TABSTOP,
        ),
        label("&Name:", (120, 124, 24, 8)),
        Item::new(
            Class::Edit,
            "",
            ID_W_NAME,
            (146, 122, 100, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        label("Pattern:", (W_LEFT, 142, 40, 8)),
        Item::new(
            Class::Edit,
            "",
            ID_W_PATTERN,
            (W_LEFT, 152, W_RIGHT - W_LEFT, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL | ES_READONLY,
        ),
        label("", (W_LEFT, 168, W_RIGHT - W_LEFT, 8)),
        Item::new(
            Class::Static,
            "",
            ID_W_ERROR,
            (W_LEFT, 168, W_RIGHT - W_LEFT, 8),
            0,
        ),
        label("&Save as:", (W_LEFT, 182, 34, 8)),
        Item::new(
            Class::Edit,
            "",
            ID_W_SAVEAS,
            (44, 180, 150, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        button("&Test", ID_W_TEST, (203, 180, 50, 14)),
        Item::new(
            Class::Static,
            "",
            ID_W_STATUS,
            (259, 182, W_RIGHT - 259, 8),
            0,
        ),
        Item::new(
            Class::Button,
            "Pre&view",
            0xFFFF,
            (W_LEFT, 198, W_RIGHT - W_LEFT, 82),
            BS_GROUPBOX,
        ),
        list(ID_W_PREVIEW, (W_LEFT + 6, 210, W_RIGHT - W_LEFT - 12, 64)),
        Item::new(
            Class::Button,
            "Save",
            IDOK,
            (W_RIGHT - 110, 286, 50, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (W_RIGHT - 50, 286, 50, 14),
            WS_TABSTOP,
        ),
    ]
}

/// §6.2's wizard as a **standard modal dialog** — the owner's direction, 2026-08-25: "Format ▸
/// define from a line is yet another terrible UI. Needs a proper dialog."
///
/// It edits `wizard` in place and answers whether Save was pressed. Everything it decides, it
/// decides by calling the model; everything it shows, it shows through [`format_field_rows`],
/// [`format_preview`] and [`format_status`], which are pure and tested.
pub fn show_format_dialog(hwnd: HWND, wizard: &mut Wizard) -> Result<bool, String> {
    // The list views are common controls, and a template that names a class nobody registered
    // opens as a dialog with a hole in it.
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LISTVIEW_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&icc);
    }
    let mut state = FormatState {
        wizard,
        accepted: false,
    };
    let t = template("Define Format", 420, 307, &format_dialog_items());
    let outcome = unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(format_proc),
            LPARAM(&mut state as *mut FormatState as isize),
        )
    };
    if outcome == -1 {
        return Err(last_error());
    }
    Ok(state.accepted)
}

/// Why a dialog did not open, in the form a person can be shown.
///
/// **`DialogBoxIndirectParamW` fails silently and this is the only place that can tell.** It
/// returns `-1` and nothing appears — no window, no message, no exception — so a discarded return
/// value turns a refused template or an exhausted handle table into a menu item that looks dead.
/// `UI-DESIGN.md` §10: a command that appears to do nothing is worse than one that says why it did
/// not.
fn last_error() -> String {
    let code = unsafe { windows::Win32::Foundation::GetLastError() };
    format!("the dialog could not be opened (error {})", code.0)
}

/// What [`format_proc`] works on for the life of the dialog.
struct FormatState<'a> {
    wizard: &'a mut Wizard,
    accepted: bool,
}

thread_local! {
    /// True while the Define Format dialog is writing its own controls.
    ///
    /// **An edit control cannot tell a typist from a `SetDlgItemTextW`** — both arrive as
    /// `EN_CHANGE` — and the dialog fills the Name box every time the selection moves. Without
    /// this, showing a Timestamp field put its token `ts` into the Name box, which came straight
    /// back as "set this field's name to ts" and was refused: the dialog opened reporting a fault
    /// it had caused itself, against a pattern that was perfectly good.
    ///
    /// **It lives here rather than in [`FormatState`], and that is the second version of this
    /// fix.** The flag has to be written before an FFI call and read inside the message that call
    /// dispatches — but the writer holds `&mut FormatState` and the reader takes its own from
    /// `DWLP_USER`, so the two alias, and a `&mut` promises the compiler that nothing else can
    /// observe what it writes. The store was simply gone from the optimised build: the guard read
    /// `false` every time and the dialog still opened accusing itself. A `Cell` in thread-local
    /// storage makes no such promise, and the dialog is modal on one thread by construction.
    static FORMAT_QUIET: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `write`, with every `EN_CHANGE` and `CBN_SELCHANGE` it provokes marked as the dialog's own.
fn format_quietly<R>(write: impl FnOnce() -> R) -> R {
    FORMAT_QUIET.with(|q| q.set(true));
    let out = write();
    FORMAT_QUIET.with(|q| q.set(false));
    out
}

/// Adds one column to a report-view list.
pub(crate) fn lv_column(list: HWND, at: i32, title: &str, width: i32) {
    let mut text = wsz(title);
    let mut col = LVCOLUMNW {
        mask: LVCF_TEXT | LVCF_WIDTH,
        cx: width,
        pszText: PWSTR(text.as_mut_ptr()),
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            list,
            LVM_INSERTCOLUMNW,
            WPARAM(at as usize),
            LPARAM(&mut col as *mut LVCOLUMNW as isize),
        );
    }
    // **Only beside the first column.** The header is created by this very insert and lives as
    // long as the control, so dressing it again for columns two, three and four is three more
    // `WM_THEMECHANGED` and three more header repaints for nothing.
    if at == 0 {
        lv_dress_header(list);
    }
}

/// Dresses a report-view list's header to the theme, **after the columns exist**.
///
/// **This is the owner's defect of 2026-10-16**, reported of the Filters dialog as *"the header
/// columns are not visible, the text is black and the background is black in dark mode"*. Every
/// dialog here with a list view had it.
///
/// **Two things were wrong, and the first fix only looked like the whole of it.** The theme class
/// was never reaching the header at all: `theme_dialog` walks the window tree at `WM_INITDIALOG`
/// and `apply_theme_tree` already has a `SysHeader32` arm, but a list view creates its header
/// **lazily**, on the first `LVM_INSERTCOLUMN` — which happens after that walk. So the one control
/// that needed dressing was the one the walk could not see.
///
/// **And dressing it is not enough**, which `header.rs` already knew and this did not: the dark
/// class gives the band its dark ground and leaves the title text at the light theme's near-black.
/// The owner said so of the grid's header a month ago in the same words, and again of this one:
/// *"the headers are still hard to read in dark mode as the headers are dark and the text is
/// also"*. The ink of a custom-drawn control's text is the device context's, so it has to be set
/// at `CDDS_ITEMPREPAINT` — and the header sends that notification to **its own parent, the list
/// view**, never to the dialog. Hence [`header_proc`]: the list is subclassed so that one message
/// can be answered.
///
/// Called from [`lv_column`] rather than from each dialog, because every one of them was wrong in
/// the same way and a fix each caller has to remember is a fix four callers will eventually not.
pub(crate) fn lv_dress_header(list: HWND) {
    use windows::core::w;
    let header = lv_header(list);
    if header.is_invalid() {
        return;
    }
    crate::controls::apply_theme_class(
        header,
        tailhawk_core::theme::theme().dark,
        w!("DarkMode_ItemsView"),
        w!("ItemsView"),
    );
    // Idempotent: `SetWindowSubclass` with the same proc and id replaces rather than stacks, so a
    // list refilled a hundred times carries one subclass.
    unsafe {
        let _ = windows::Win32::UI::Shell::SetWindowSubclass(
            list,
            Some(header_proc),
            HEADER_SUBCLASS,
            0,
        );
    }
}

/// The id this file's list-view subclass is registered under.
const HEADER_SUBCLASS: usize = 0x7A11;

/// A report-view list's header window, or an invalid handle before one exists.
fn lv_header(list: HWND) -> HWND {
    const LVM_GETHEADER: u32 = LVM_FIRST + 31;
    let header = unsafe { SendMessageW(list, LVM_GETHEADER, WPARAM(0), LPARAM(0)) };
    HWND(header.0 as *mut core::ffi::c_void)
}

/// Answers the header's `NM_CUSTOMDRAW` on the list view's behalf, so its titles are drawn in the
/// theme's ink. See [`lv_dress_header`] for why this cannot live in the dialog procedure.
///
/// Everything else goes straight on to the list view, including the list's *own* custom draw —
/// that one is sent **by** this window to the dialog and never arrives here.
unsafe extern "system" fn header_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::LRESULT;
    if msg == WM_NOTIFY && lparam.0 != 0 {
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.code == crate::header::NM_CUSTOMDRAW && header.hwndFrom == lv_header(hwnd) {
            if let Some(answer) =
                unsafe { crate::header::custom_draw(lparam, crate::header::header_ink()) }
            {
                return LRESULT(answer);
            }
        }
    }
    unsafe { windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// Fills a two-column list view with `(name, value)` pairs — the detail window's *Fields* page.
///
/// **The columns are rebuilt with the rows**, because the pairs come from whatever format the
/// record was parsed by and a different record may have different fields entirely.
pub fn lv_fill_pairs(list: HWND, pairs: &[(String, String)]) {
    lv_reset(list);
    lv_column(list, 0, "Field", 110);
    lv_column(list, 1, "Value", 320);
    for (at, (name, value)) in pairs.iter().enumerate() {
        lv_row(list, at as i32, &[name.clone(), value.clone()]);
    }
    // **The value column takes the rest of the width**, so there is no dead strip beside it with a
    // header divider over it — the same thing the applications picker does with its one column.
    unsafe {
        SendMessageW(
            list,
            LVM_SETCOLUMNWIDTH,
            WPARAM(1),
            LPARAM(LVSCW_AUTOSIZE_USEHEADER),
        );
    }
}

/// Clears a report-view list's rows and its columns, so a second fill does not inherit the first's
/// headings.
pub(crate) fn lv_reset(list: HWND) {
    unsafe {
        SendMessageW(list, LVM_DELETEALLITEMS, WPARAM(0), LPARAM(0));
        while SendMessageW(list, LVM_DELETECOLUMN, WPARAM(0), LPARAM(0)).0 != 0 {}
    }
}

/// Appends one row of text to a report-view list.
pub(crate) fn lv_row(list: HWND, at: i32, cells: &[String]) {
    let Some((first, rest)) = cells.split_first() else {
        return;
    };
    let mut text = wsz(first);
    let mut item = LVITEMW {
        mask: LVIF_TEXT,
        iItem: at,
        pszText: PWSTR(text.as_mut_ptr()),
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            list,
            LVM_INSERTITEMW,
            WPARAM(0),
            LPARAM(&mut item as *mut LVITEMW as isize),
        );
    }
    for (i, cell) in rest.iter().enumerate() {
        let mut text = wsz(cell);
        let mut sub = LVITEMW {
            mask: LVIF_TEXT,
            iItem: at,
            iSubItem: i as i32 + 1,
            pszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                list,
                LVM_SETITEMTEXTW,
                WPARAM(at as usize),
                LPARAM(&mut sub as *mut LVITEMW as isize),
            );
        }
    }
}

/// Rewrites one row's cells in place, leaving the list's columns, scroll and check boxes alone.
///
/// **For a list that is rebuilt as somebody types.** A full refill resets the scroll position and
/// re-selects, and the filters dialog does it on every keystroke so the row keeps up with the
/// phrase box; doing that by tearing the list down and building it again also meant re-inserting
/// four columns and re-dressing the header each time. Only the cells change, so only the cells are
/// written.
pub(crate) fn lv_set_row(list: HWND, at: i32, cells: &[String]) {
    for (i, cell) in cells.iter().enumerate() {
        let mut text = wsz(cell);
        let mut sub = LVITEMW {
            mask: LVIF_TEXT,
            iItem: at,
            iSubItem: i as i32,
            pszText: PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                list,
                LVM_SETITEMTEXTW,
                WPARAM(at as usize),
                LPARAM(&mut sub as *mut LVITEMW as isize),
            );
        }
    }
}

/// The example edit's selection, as byte offsets into the example — the one gesture the dialog
/// replaces the overlay's invisible drag handles with.
///
/// `None` when nothing is selected: a caret is a point, and every verb that uses this wants a
/// span. Callers say so rather than guessing at one.
fn format_selection(hdlg: HWND, example: &str) -> Option<std::ops::Range<usize>> {
    let mut start = 0u32;
    let mut end = 0u32;
    unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_W_EXAMPLE),
            EM_GETSEL,
            WPARAM(&mut start as *mut u32 as usize),
            LPARAM(&mut end as *mut u32 as isize),
        );
    }
    let from = byte_at_utf16(example, start as usize);
    let to = byte_at_utf16(example, end as usize);
    (from < to).then_some(from..to)
}

/// Puts the whole of `wizard` back on screen — fields, pattern, fault, and the readout — after
/// anything at all changes it. **One refresh, called from every verb**, because the alternative is
/// a dialog where four of five buttons update the pattern and the fifth is the one that ships.
fn format_refresh(hdlg: HWND, state: &mut FormatState, keep: Option<usize>) {
    let Ok(fields) = (unsafe { GetDlgItem(hdlg, i32::from(ID_W_FIELDS)) }) else {
        return;
    };
    let rows = format_field_rows(state.wizard);
    lv_reset(fields);
    lv_column(fields, 0, "Text", 150);
    lv_column(fields, 1, "Role", 70);
    lv_column(fields, 2, "Becomes", 80);
    for (i, row) in rows.iter().enumerate() {
        lv_row(
            fields,
            i as i32,
            &[row.text.clone(), row.role.clone(), row.token.clone()],
        );
    }
    if let Some(at) = keep.filter(|&a| a < rows.len()) {
        lv_select(fields, at);
    }
    let pattern = wsz(&state.wizard.template());
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_PATTERN), PCWSTR(pattern.as_ptr()));
    }
    let error = wsz(&state.wizard.error().unwrap_or_default());
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_ERROR), PCWSTR(error.as_ptr()));
    }
    let status = wsz(&format_status(state.wizard.last_test()));
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_STATUS), PCWSTR(status.as_ptr()));
    }
    format_show_role(hdlg, state, keep);
}

/// Points the Role combo and Name box at the selected field, and greys them when nothing is
/// selected — the §1.1 rule the menus keep, applied to the two controls that have a subject.
fn format_show_role(hdlg: HWND, state: &mut FormatState, at: Option<usize>) {
    let field = at.and_then(|i| state.wizard.fields().get(i));
    let on = field.is_some();
    for id in [
        ID_W_ROLE,
        ID_W_NAME,
        ID_W_BOUNDS,
        ID_W_SPLIT,
        ID_W_MERGE,
        ID_W_REMOVE,
    ] {
        if let Ok(control) = unsafe { GetDlgItem(hdlg, i32::from(id)) } {
            unsafe {
                let _ = EnableWindow(control, on);
            }
        }
    }
    let Some(field) = field else {
        return;
    };
    let chosen = FORMAT_ROLES
        .iter()
        .position(|(_, r)| *r == field.role)
        .unwrap_or(0);
    let name = wsz(&field.name);
    format_quietly(|| unsafe {
        SendDlgItemMessageW(
            hdlg,
            i32::from(ID_W_ROLE),
            CB_SETCURSEL,
            WPARAM(chosen),
            LPARAM(0),
        );
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_NAME), PCWSTR(name.as_ptr()));
    });
}

/// Reports a refusal from the model where the user is looking. The wizard's own errors are
/// sentences — "that crosses the field before it" — and they belong on the fault line, not in a
/// message box that has to be dismissed before the next attempt.
fn format_say(hdlg: HWND, why: &str) {
    let text = wsz(why);
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_ERROR), PCWSTR(text.as_ptr()));
    }
}

/// Runs §6.2's **Test** and fills the preview from what came back.
fn format_test(hdlg: HWND, state: &mut FormatState) {
    let (columns, rows) = {
        let test = state.wizard.test().clone();
        let samples = state.wizard.samples().to_vec();
        (
            test.columns.clone(),
            format_preview(&test, &samples, W_PREVIEW_ROWS),
        )
    };
    let Ok(preview) = (unsafe { GetDlgItem(hdlg, i32::from(ID_W_PREVIEW)) }) else {
        return;
    };
    lv_reset(preview);
    if columns.is_empty() {
        lv_column(preview, 0, "Preview", 380);
    } else {
        for (i, title) in columns.iter().enumerate() {
            lv_column(preview, i as i32, title, 100);
        }
    }
    for (i, row) in rows.iter().enumerate() {
        // An unmatched sample is shown as such rather than dropped: §1.1's "never silently drop",
        // and the row the user most wants to see when the rate is not 100%.
        let cells = row.clone().unwrap_or_else(|| {
            let mut cells = vec!["— did not match —".to_owned()];
            cells.extend(std::iter::repeat_n(
                String::new(),
                columns.len().saturating_sub(1),
            ));
            cells
        });
        lv_row(preview, i as i32, &cells);
    }
    let status = wsz(&format_status(state.wizard.last_test()));
    unsafe {
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_STATUS), PCWSTR(status.as_ptr()));
    }
}

/// The selected row of a report-view list, or `None`.
pub(crate) fn lv_selected(list: HWND) -> Option<usize> {
    let found = unsafe {
        SendMessageW(
            list,
            LVM_GETNEXTITEM,
            WPARAM(usize::MAX),
            LPARAM(LVNI_SELECTED as isize),
        )
    };
    usize::try_from(found.0).ok()
}

/// Selects row `at`, so an edit that reorders the fields leaves the pointer somewhere sensible.
pub(crate) fn lv_select(list: HWND, at: usize) {
    let item = LVITEMW {
        state: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED | LVIS_FOCUSED),
        stateMask: LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED | LVIS_FOCUSED),
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            list,
            LVM_SETITEMSTATE,
            WPARAM(at),
            LPARAM(&item as *const LVITEMW as isize),
        );
    }
}

/// Empties a tree view.
pub(crate) fn tv_reset(tree: HWND) {
    unsafe {
        SendMessageW(tree, TVM_DELETEITEM, WPARAM(0), LPARAM(TVI_ROOT.0));
    }
}

/// Appends one item under `parent` (`None` for a root), carrying `data`, and hands back its handle.
///
/// **The text buffer must outlive the send and no longer.** `TVITEMW::pszText` is a pointer the
/// control copies from during `TVM_INSERTITEMW`, so the local `Vec` is exactly the right lifetime —
/// which is the same contract [`lv_row`] works to, beside it.
pub(crate) fn tv_item(tree: HWND, parent: Option<HTREEITEM>, text: &str, data: isize) -> HTREEITEM {
    let mut wide = wsz(text);
    let insert = TVINSERTSTRUCTW {
        hParent: parent.unwrap_or(TVI_ROOT),
        hInsertAfter: TVI_LAST,
        // `TVINSERTSTRUCTW`'s last member is a union of `TVITEMW` and the extended `TVITEMEXW`,
        // and comctl32 reads whichever the struct's own size says it was given. The `windows`
        // crate names it `Anonymous`, so the field is spelled rather than inferred.
        Anonymous: TVINSERTSTRUCTW_0 {
            itemex: TVITEMEXW {
                mask: TVIF_TEXT | TVIF_PARAM,
                pszText: PWSTR(wide.as_mut_ptr()),
                lParam: LPARAM(data),
                ..Default::default()
            },
        },
    };
    let made = unsafe {
        SendMessageW(
            tree,
            TVM_INSERTITEMW,
            WPARAM(0),
            LPARAM(&insert as *const TVINSERTSTRUCTW as isize),
        )
    };
    HTREEITEM(made.0)
}

/// Selects `item`, so a refill leaves the pointer where the reader left it.
pub(crate) fn tv_select(tree: HWND, item: HTREEITEM) {
    unsafe {
        SendMessageW(
            tree,
            TVM_SELECTITEM,
            WPARAM(TVGN_CARET as usize),
            LPARAM(item.0),
        );
    }
}

/// Takes the checkbox off one item.
///
/// **`TVS_CHECKBOXES` is all-or-nothing, so the exception is drawn here.** A tree view with that
/// style gives every item a state image, and the state image *is* the checkbox \u2014 index 1 unticked,
/// 2 ticked. Setting it to **0** means "no state image", which is how Windows itself hides the box
/// on a row that is not a choice. The owner, 2026-10-22: *"the checkboxes sshould be on the tails,
/// not the sources"*.
pub(crate) fn tv_no_checkbox(tree: HWND, item: HTREEITEM) {
    let mut it = TVITEMW {
        mask: TVIF_STATE,
        hItem: item,
        state: TREE_VIEW_ITEM_STATE_FLAGS(0),
        stateMask: TVIS_STATEIMAGEMASK,
        ..Default::default()
    };
    unsafe {
        SendMessageW(
            tree,
            TVM_SETITEMW,
            WPARAM(0),
            LPARAM(&mut it as *mut TVITEMW as isize),
        );
    }
}

/// The `lParam` of every ticked item, walked depth-first.
///
/// **Ticked is state image 2**, which is the second of the two the control draws; anything else \u2014
/// unticked, or the 0 that [`tv_no_checkbox`] leaves on a source \u2014 is not a choice the reader made.
pub(crate) fn tv_checked(tree: HWND) -> Vec<isize> {
    fn walk(tree: HWND, from: HTREEITEM, out: &mut Vec<isize>) {
        let mut item = from;
        while item.0 != 0 {
            let mut it = TVITEMW {
                mask: TVIF_STATE | TVIF_PARAM,
                hItem: item,
                stateMask: TVIS_STATEIMAGEMASK,
                ..Default::default()
            };
            let got = unsafe {
                SendMessageW(
                    tree,
                    TVM_GETITEMW,
                    WPARAM(0),
                    LPARAM(&mut it as *mut TVITEMW as isize),
                )
            };
            if got.0 != 0 && (it.state.0 >> 12) == 2 {
                out.push(it.lParam.0);
            }
            let child = unsafe {
                SendMessageW(
                    tree,
                    TVM_GETNEXTITEM,
                    WPARAM(TVGN_CHILD as usize),
                    LPARAM(item.0),
                )
            };
            if child.0 != 0 {
                walk(tree, HTREEITEM(child.0), out);
            }
            let next = unsafe {
                SendMessageW(
                    tree,
                    TVM_GETNEXTITEM,
                    WPARAM(TVGN_NEXT as usize),
                    LPARAM(item.0),
                )
            };
            item = HTREEITEM(next.0);
        }
    }
    let root =
        unsafe { SendMessageW(tree, TVM_GETNEXTITEM, WPARAM(TVGN_ROOT as usize), LPARAM(0)) };
    let mut out = Vec::new();
    if root.0 != 0 {
        walk(tree, HTREEITEM(root.0), &mut out);
    }
    out
}

/// Opens `item` so its children are visible.
pub(crate) fn tv_expand(tree: HWND, item: HTREEITEM) {
    unsafe {
        SendMessageW(
            tree,
            TVM_EXPAND,
            WPARAM(TVE_EXPAND.0 as usize),
            LPARAM(item.0),
        );
    }
}

/// The Import Layout dialog's controls — §6.3 as [`format_dialog_items`]'s sibling, and shaped
/// like it on purpose: the same pattern box, fault line, Save as, Test and preview in the same
/// places, so the two doors to one artefact do not have to be learned twice.
///
/// Where §6.2 has an example line and a field list, §6.3 has a **paste box** and a list of what
/// the folder scan found — because that is the whole difference between them.
fn import_dialog_items() -> Vec<Item> {
    const BS_GROUPBOX: u32 = 0x0007;
    const ES_WANTRETURN: u32 = 0x1000;
    let label =
        |text: &str, at: (i16, i16, i16, i16)| Item::new(Class::Static, text, 0xFFFF, at, 0);
    vec![
        label(
            "&Layout — paste the one from your logging config:",
            (W_LEFT, 7, 300, 8),
        ),
        Item::new(
            Class::Edit,
            "",
            ID_I_LAYOUT,
            (W_LEFT, 17, W_RIGHT - W_LEFT, 30),
            WS_BORDER | WS_TABSTOP | WS_VSCROLL | ES_MULTILINE | ES_WANTRETURN,
        ),
        label("Recognised as:", (W_LEFT, 53, 56, 8)),
        Item::new(
            Class::Static,
            "",
            ID_I_RECOGNISED,
            (66, 53, W_RIGHT - 66, 8),
            0,
        ),
        label("F&ound beside this log:", (W_LEFT, 68, 100, 8)),
        Item::new(
            Class::Named("SysListView32"),
            "",
            ID_I_FOUND,
            (W_LEFT, 78, W_BUTTON_X - W_LEFT - 6, 62),
            WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        ),
        Item::new(
            Class::Button,
            "&Use this one",
            ID_I_USE,
            (W_BUTTON_X, 78, W_BUTTON_W, 14),
            WS_TABSTOP,
        ),
        label("Pattern:", (W_LEFT, 146, 40, 8)),
        Item::new(
            Class::Edit,
            "",
            ID_W_PATTERN,
            (W_LEFT, 156, W_RIGHT - W_LEFT, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL | ES_READONLY,
        ),
        Item::new(
            Class::Static,
            "",
            ID_W_ERROR,
            (W_LEFT, 172, W_RIGHT - W_LEFT, 8),
            0,
        ),
        label("&Save as:", (W_LEFT, 186, 34, 8)),
        Item::new(
            Class::Edit,
            "",
            ID_W_SAVEAS,
            (44, 184, 150, 12),
            WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL,
        ),
        Item::new(
            Class::Button,
            "&Test",
            ID_W_TEST,
            (203, 184, 50, 14),
            WS_TABSTOP,
        ),
        Item::new(
            Class::Static,
            "",
            ID_W_STATUS,
            (259, 186, W_RIGHT - 259, 8),
            0,
        ),
        Item::new(
            Class::Button,
            "Pre&view",
            0xFFFF,
            (W_LEFT, 202, W_RIGHT - W_LEFT, 82),
            BS_GROUPBOX,
        ),
        Item::new(
            Class::Named("SysListView32"),
            "",
            ID_W_PREVIEW,
            (W_LEFT + 6, 214, W_RIGHT - W_LEFT - 12, 64),
            WS_BORDER | WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        ),
        Item::new(
            Class::Button,
            "Save",
            IDOK,
            (W_RIGHT - 110, 290, 50, 14),
            WS_TABSTOP | BS_DEFPUSHBUTTON,
        ),
        Item::new(
            Class::Button,
            "Cancel",
            IDCANCEL,
            (W_RIGHT - 50, 290, 50, 14),
            WS_TABSTOP,
        ),
    ]
}

/// §6.3's import as a **standard modal dialog**, for the reason §6.2's is one: it was the same
/// drawn sheet, and the owner has already said what that is.
///
/// `found` is `template::scan`'s answer, listed under the paste box rather than behind a second
/// command — taking one is a shortcut *into* the box, not a separate path, so whatever is imported
/// went through the same door and can be edited before it is saved.
pub fn show_import_dialog(
    hwnd: HWND,
    wizard: &mut Wizard,
    found: &[tailhawk_core::template::Found],
) -> Result<bool, String> {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LISTVIEW_CLASSES,
    };
    unsafe {
        let _ = InitCommonControlsEx(&icc);
    }
    let mut state = ImportState {
        wizard,
        found: found.to_vec(),
        accepted: false,
    };
    let t = template("Import Layout", 420, 311, &import_dialog_items());
    let outcome = unsafe {
        DialogBoxIndirectParamW(
            None,
            t.as_ptr() as *const DLGTEMPLATE,
            hwnd,
            Some(import_proc),
            LPARAM(&mut state as *mut ImportState as isize),
        )
    };
    if outcome == -1 {
        return Err(last_error());
    }
    Ok(state.accepted)
}

/// What [`import_proc`] works on for the life of the dialog.
struct ImportState<'a> {
    wizard: &'a mut Wizard,
    found: Vec<tailhawk_core::template::Found>,
    accepted: bool,
}

/// Puts the layout's consequences back on screen: what it was recognised as, the pattern, and the
/// fault. The paste box itself is left alone — it is where the caret is.
fn import_refresh(hdlg: HWND, state: &ImportState) {
    let layout = read_dlg_text(hdlg, ID_I_LAYOUT);
    let recognised = wsz(&recognised_label(&layout));
    let pattern = wsz(&state.wizard.template());
    // An empty box has not failed to compile; it has not been asked to.
    let error = wsz(&if layout.trim().is_empty() {
        String::new()
    } else {
        state.wizard.error().unwrap_or_default()
    });
    let status = wsz(&format_status(state.wizard.last_test()));
    unsafe {
        let _ = SetDlgItemTextW(
            hdlg,
            i32::from(ID_I_RECOGNISED),
            PCWSTR(recognised.as_ptr()),
        );
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_PATTERN), PCWSTR(pattern.as_ptr()));
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_ERROR), PCWSTR(error.as_ptr()));
        let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_STATUS), PCWSTR(status.as_ptr()));
    }
}

/// The Import Layout dialog's proc.
unsafe extern "system" fn import_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            let state = unsafe { &mut *(lparam.0 as *mut ImportState) };
            for id in [ID_I_FOUND, ID_W_PREVIEW] {
                if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(id)) } {
                    unsafe {
                        SendMessageW(
                            list,
                            LVM_SETEXTENDEDLISTVIEWSTYLE,
                            WPARAM(0),
                            LPARAM(LVS_EX_FULLROWSELECT as isize),
                        );
                    }
                }
            }
            if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_I_FOUND)) } {
                lv_reset(list);
                lv_column(list, 0, "File", 110);
                lv_column(list, 1, "Language", 120);
                lv_column(list, 2, "Layout", 240);
                let rows = import_found_rows(&state.found);
                for (i, row) in rows.iter().enumerate() {
                    lv_row(
                        list,
                        i as i32,
                        &[row.file.clone(), row.language.clone(), row.layout.clone()],
                    );
                }
                if !rows.is_empty() {
                    lv_select(list, 0);
                }
            }
            let seed = wsz(match state.wizard.source() {
                tailhawk_core::wizard::Source::Layout { template, .. } => template.as_str(),
                tailhawk_core::wizard::Source::Example { .. } => "",
            });
            let name = wsz(&state.wizard.name);
            format_quietly(|| unsafe {
                let _ = SetDlgItemTextW(hdlg, i32::from(ID_I_LAYOUT), PCWSTR(seed.as_ptr()));
                let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_SAVEAS), PCWSTR(name.as_ptr()));
            });
            import_refresh(hdlg, state);
            // §6.3 opens on the paste box, and **returning 0 without setting focus leaves it
            // nowhere** — which is not merely untidy: the dialog then answers no mnemonic at all,
            // so `Alt+U` for "Use this one" did nothing until this line existed.
            if let Ok(box_) = unsafe { GetDlgItem(hdlg, i32::from(ID_I_LAYOUT)) } {
                unsafe {
                    let _ = SetFocus(box_);
                }
            }
            0
        }
        WM_COMMAND => {
            let state = unsafe {
                (GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) as *mut ImportState)
                    .as_mut()
            };
            let Some(state) = state else {
                return 0;
            };
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if FORMAT_QUIET.with(|q| q.get()) && matches!(code, EN_CHANGE | CBN_SELCHANGE) {
                return 0;
            }
            match (id, code) {
                (IDOK, _) => {
                    let name = read_dlg_text(hdlg, ID_W_SAVEAS);
                    if name.trim().is_empty() {
                        format_say(hdlg, "name the format before saving it");
                    } else if read_dlg_text(hdlg, ID_I_LAYOUT).trim().is_empty() {
                        format_say(hdlg, "paste a layout first");
                    } else if let Some(why) = state.wizard.error() {
                        format_say(hdlg, &why);
                    } else {
                        state.wizard.name = name;
                        state.accepted = true;
                        unsafe {
                            let _ = EndDialog(hdlg, 1);
                        }
                    }
                }
                (IDCANCEL, _) => unsafe {
                    let _ = EndDialog(hdlg, 0);
                },
                (ID_I_LAYOUT, EN_CHANGE) => {
                    let text = read_dlg_text(hdlg, ID_I_LAYOUT);
                    // A refusal keeps the model as it was and is *said* — the box keeps what was
                    // typed while the model keeps what it will compile, and the two disagreeing
                    // silently is how a save writes something the box was not showing.
                    match state.wizard.repaste(&text) {
                        Err(why) => format_say(hdlg, &why),
                        Ok(()) => import_refresh(hdlg, state),
                    }
                }
                (ID_I_USE, _) => {
                    let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_I_FOUND)) }) else {
                        return 0;
                    };
                    match lv_selected(list).and_then(|at| state.found.get(at).map(|f| (at, f))) {
                        None => format_say(hdlg, "choose one of the layouts found first"),
                        Some((at, f)) => {
                            // Numbered **within its own config file**, not by the list's index —
                            // see [`nth_in_file`]. The number becomes the definition's name.
                            let mut taken = Wizard::from_found(f, nth_in_file(&state.found, at));
                            // **The list picks the layout, not the name.** Whatever the user has
                            // already typed into Save as — and the glob they chose — survives
                            // browsing the findings; silently renaming a definition because
                            // someone looked at a list is not what a list is for.
                            let chosen = read_dlg_text(hdlg, ID_W_SAVEAS);
                            if !chosen.trim().is_empty() {
                                taken.name = chosen;
                            }
                            taken.glob = state.wizard.glob.clone();
                            taken.set_samples(state.wizard.samples().to_vec());
                            let layout = wsz(&taken.template());
                            let name = wsz(&taken.name);
                            *state.wizard = taken;
                            format_quietly(|| unsafe {
                                let _ = SetDlgItemTextW(
                                    hdlg,
                                    i32::from(ID_I_LAYOUT),
                                    PCWSTR(layout.as_ptr()),
                                );
                                let _ = SetDlgItemTextW(
                                    hdlg,
                                    i32::from(ID_W_SAVEAS),
                                    PCWSTR(name.as_ptr()),
                                );
                            });
                            import_refresh(hdlg, state);
                        }
                    }
                }
                (ID_W_TEST, _) => {
                    let mut borrowed = FormatState {
                        wizard: state.wizard,
                        accepted: false,
                    };
                    format_test(hdlg, &mut borrowed);
                }
                _ => return 0,
            }
            1
        }
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), 0);
            }
            0
        }
        _ => 0,
    }
}

/// The Define Format dialog's proc. Every arm does the same three things: ask the model, report a
/// refusal if it refused, refresh. Nothing here decides what a field may be — that is
/// [`tailhawk_core::wizard`]'s, and it already says so in sentences.
unsafe extern "system" fn format_proc(
    hdlg: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> isize {
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORDLG
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORSTATIC
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLOREDIT
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORLISTBOX
        | windows::Win32::UI::WindowsAndMessaging::WM_CTLCOLORBTN => {
            dialog_colours(hdlg, msg, wparam)
        }
        WM_INITDIALOG => {
            theme_dialog(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), lparam.0);
            }
            let state = unsafe { &mut *(lparam.0 as *mut FormatState) };
            for (label, _) in FORMAT_ROLES {
                let text = wsz(label);
                unsafe {
                    SendDlgItemMessageW(
                        hdlg,
                        i32::from(ID_W_ROLE),
                        CB_ADDSTRING,
                        WPARAM(0),
                        LPARAM(text.as_ptr() as isize),
                    );
                }
            }
            let example = wsz(state.wizard.example().unwrap_or_default());
            let name = wsz(&state.wizard.name);
            unsafe {
                let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_EXAMPLE), PCWSTR(example.as_ptr()));
                let _ = SetDlgItemTextW(hdlg, i32::from(ID_W_SAVEAS), PCWSTR(name.as_ptr()));
            }
            for id in [ID_W_FIELDS, ID_W_PREVIEW] {
                if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(id)) } {
                    unsafe {
                        SendMessageW(
                            list,
                            LVM_SETEXTENDEDLISTVIEWSTYLE,
                            WPARAM(0),
                            LPARAM(LVS_EX_FULLROWSELECT as isize),
                        );
                    }
                }
            }
            format_refresh(hdlg, state, Some(0));
            // The field list is what the dialog is about, and every verb beside it acts on the
            // row selected there — so that is where the keyboard starts, not on the last button
            // Windows happens to reach.
            if let Ok(fields) = unsafe { GetDlgItem(hdlg, i32::from(ID_W_FIELDS)) } {
                unsafe {
                    let _ = SetFocus(fields);
                }
            }
            0
        }
        WM_NOTIFY => {
            let header = unsafe { &*(lparam.0 as *const NMHDR) };
            if header.idFrom == ID_W_FIELDS as usize && header.code == LVN_ITEMCHANGED {
                if let Some(state) = format_state(hdlg) {
                    if let Ok(list) = unsafe { GetDlgItem(hdlg, i32::from(ID_W_FIELDS)) } {
                        format_show_role(hdlg, state, lv_selected(list));
                    }
                }
            }
            0
        }
        WM_COMMAND => {
            let Some(state) = format_state(hdlg) else {
                return 0;
            };
            let id = (wparam.0 & 0xFFFF) as u16;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let Ok(list) = (unsafe { GetDlgItem(hdlg, i32::from(ID_W_FIELDS)) }) else {
                return 0;
            };
            if FORMAT_QUIET.with(|q| q.get()) && matches!(code, EN_CHANGE | CBN_SELCHANGE) {
                return 0;
            }
            let at = lv_selected(list);
            let example = state.wizard.example().unwrap_or_default().to_owned();
            match (id, code) {
                (IDOK, _) => {
                    // **Save refuses here, where the user is looking.** Letting a nameless or
                    // uncompilable format close the dialog and fail in the status bar would put
                    // the reason a long way from the controls that fix it — and would leave the
                    // shell holding a wizard it must then either drop or draw.
                    let name = read_dlg_text(hdlg, ID_W_SAVEAS);
                    if name.trim().is_empty() {
                        format_say(hdlg, "name the format before saving it");
                        if let Ok(box_) = unsafe { GetDlgItem(hdlg, i32::from(ID_W_SAVEAS)) } {
                            unsafe {
                                let _ = SetFocus(box_);
                            }
                        }
                    } else if let Some(why) = state.wizard.error() {
                        format_say(hdlg, &why);
                    } else {
                        state.wizard.name = name;
                        state.accepted = true;
                        unsafe {
                            let _ = EndDialog(hdlg, 1);
                        }
                    }
                }
                (IDCANCEL, _) => unsafe {
                    let _ = EndDialog(hdlg, 0);
                },
                (ID_W_TEST, _) => format_test(hdlg, state),
                (ID_W_ROLE, CBN_SELCHANGE) => {
                    let chosen = unsafe {
                        SendDlgItemMessageW(
                            hdlg,
                            i32::from(ID_W_ROLE),
                            CB_GETCURSEL,
                            WPARAM(0),
                            LPARAM(0),
                        )
                        .0
                    };
                    if let (Some(at), Some((_, role))) = (
                        at,
                        usize::try_from(chosen)
                            .ok()
                            .and_then(|c| FORMAT_ROLES.get(c)),
                    ) {
                        if let Err(why) = state.wizard.set_role(at, *role) {
                            format_say(hdlg, &why);
                        } else {
                            format_refresh(hdlg, state, Some(at));
                        }
                    }
                }
                (ID_W_NAME, EN_CHANGE) => {
                    if let Some(at) = at {
                        let name = read_dlg_text(hdlg, ID_W_NAME);
                        if let Err(why) = state.wizard.set_name(at, &name) {
                            format_say(hdlg, &why);
                        } else {
                            // The list and the pattern follow the name, but the Name box must not
                            // be rewritten from under the caret while it is being typed in.
                            let rows = format_field_rows(state.wizard);
                            if let Some(row) = rows.get(at) {
                                let token = wsz(&row.token);
                                unsafe {
                                    SendMessageW(
                                        list,
                                        LVM_SETITEMTEXTW,
                                        WPARAM(at),
                                        LPARAM(&mut LVITEMW {
                                            mask: LVIF_TEXT,
                                            iItem: at as i32,
                                            iSubItem: 2,
                                            pszText: PWSTR(token.as_ptr() as *mut u16),
                                            ..Default::default()
                                        }
                                            as *mut LVITEMW
                                            as isize),
                                    );
                                }
                            }
                            let pattern = wsz(&state.wizard.template());
                            unsafe {
                                let _ = SetDlgItemTextW(
                                    hdlg,
                                    i32::from(ID_W_PATTERN),
                                    PCWSTR(pattern.as_ptr()),
                                );
                            }
                        }
                    }
                }
                (ID_W_BOUNDS, _) => match (at, format_selection(hdlg, &example)) {
                    (Some(at), Some(span)) => {
                        // The end first: moving the start past the old end would be refused as an
                        // empty field, and a two-step edit must not fail on its own first half.
                        let widen = span.end >= state.wizard.fields()[at].end;
                        let order = if widen {
                            [(Edge::End, span.end), (Edge::Start, span.start)]
                        } else {
                            [(Edge::Start, span.start), (Edge::End, span.end)]
                        };
                        let mut failed = None;
                        for (edge, to) in order {
                            if let Err(why) = state.wizard.move_boundary(at, edge, to) {
                                failed = Some(why);
                                break;
                            }
                        }
                        match failed {
                            Some(why) => format_say(hdlg, &why),
                            None => format_refresh(hdlg, state, Some(at)),
                        }
                    }
                    (None, _) => format_say(hdlg, "select a field first"),
                    (_, None) => format_say(hdlg, "select part of the example line first"),
                },
                (ID_W_SPLIT, _) => match (at, format_selection(hdlg, &example)) {
                    (Some(at), Some(span)) => match state.wizard.split(at, span.start) {
                        Err(why) => format_say(hdlg, &why),
                        Ok(()) => format_refresh(hdlg, state, Some(at)),
                    },
                    (None, _) => format_say(hdlg, "select a field first"),
                    (_, None) => format_say(hdlg, "select where in the example to split it"),
                },
                (ID_W_ADD, _) => match format_selection(hdlg, &example) {
                    Some(span) => match state.wizard.add_field(span, Role::Named, "column") {
                        Err(why) => format_say(hdlg, &why),
                        Ok(added) => format_refresh(hdlg, state, Some(added)),
                    },
                    None => format_say(hdlg, "select the part of the example to make a field"),
                },
                (ID_W_MERGE, _) => match at {
                    Some(at) => match state.wizard.merge(at) {
                        Err(why) => format_say(hdlg, &why),
                        Ok(()) => format_refresh(hdlg, state, Some(at)),
                    },
                    None => format_say(hdlg, "select a field first"),
                },
                (ID_W_REMOVE, _) => match at {
                    Some(at) => match state.wizard.remove_field(at) {
                        Err(why) => format_say(hdlg, &why),
                        Ok(()) => format_refresh(hdlg, state, Some(at.saturating_sub(1))),
                    },
                    None => format_say(hdlg, "select a field first"),
                },
                _ => return 0,
            }
            1
        }
        WM_DESTROY => {
            drop_dialog_brush(hdlg);
            unsafe {
                SetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER), 0);
            }
            0
        }
        _ => 0,
    }
}

/// The dialog's state, or `None` before `WM_INITDIALOG` has stored it — which is a real moment,
/// since Windows sends a control's messages before then.
fn format_state<'a>(hdlg: HWND) -> Option<&'a mut FormatState<'a>> {
    unsafe {
        (GetWindowLongPtrW(hdlg, WINDOW_LONG_PTR_INDEX(DWLP_USER)) as *mut FormatState).as_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{KeymapRow, KeymapSection};

    /// **One application is not "1 applications".** The picker's count line had the same defect the
    /// status bar had in six places, and survived every sweep of it: the text goes to a dialog
    /// control through `SetDlgItemTextW`, so nothing grepping for status-bar composition could see
    /// it. The *cut* clause is `LOKI.md` §6's disclosure and is asserted here unchanged — a count
    /// that is a floor must say so, and this test exists partly to stop a later tidy losing it.
    #[test]
    fn the_picker_counts_applications_in_the_number_there_are() {
        assert_eq!(
            apps_count_text(1, None, 1, false),
            "1 application, 1 chosen",
            "one of a thing, twice over"
        );
        assert_eq!(
            apps_count_text(78, None, 2, false),
            "78 applications, 2 chosen"
        );
        assert_eq!(
            apps_count_text(0, None, 0, false),
            "0 applications, 0 chosen",
            "zero is plural in English"
        );
        assert_eq!(
            apps_count_text(78, Some(3), 5, false),
            "78 applications, 3 shown, 5 chosen",
            "a filter says how much it kept, and the choices it hides are still counted"
        );

        let cut = apps_count_text(tailhawk_core::apps::MAX_APPS, None, 1, true);
        assert!(
            cut.starts_with("512 applications, 1 chosen — the server offered more than 512"),
            "§6's disclosure survives, and the count still agrees: {cut}"
        );
        assert!(cut.ends_with("and the rest are not listed"), "{cut}");
    }

    fn two_items() -> Vec<Item> {
        vec![
            Item::new(Class::Static, "&Theme:", 0xFFFF, (7, 9, 44, 8), 0),
            Item::new(Class::Button, "OK", IDOK, (105, 65, 50, 14), 1),
        ]
    }

    /// A rule's error is folded onto one line, because the line it is shown on is one line high.
    ///
    /// **The part that matters is the last part.** `regex`'s parse errors are laid out over four
    /// lines with a caret diagram in the middle, and a single-line `Static` shows the first of
    /// them — `exception: regex parse error:` — which says only that something is wrong, not what.
    /// Folding puts `error: unclosed group` back on screen.
    #[test]
    fn a_rules_error_is_folded_onto_the_one_line_it_is_shown_on() {
        let sprawling =
            "exception: regex parse error:\n    ERROR(\n         ^\nerror: unclosed group";
        let folded = one_line(sprawling);
        assert!(!folded.contains('\n'), "no newlines survive: {folded}");
        assert!(
            folded.contains("unclosed group"),
            "the part that says what is wrong survives: {folded}"
        );
        assert!(
            folded.starts_with("exception: regex parse error"),
            "and it still starts with the rule it belongs to: {folded}"
        );
        assert!(
            !folded.contains("  "),
            "the caret diagram's indentation is not carried across: {folded}"
        );
        assert_eq!(one_line("already one line"), "already one line");
        assert_eq!(one_line(""), "");
    }

    /// What the Go to line box makes of what is in it, including the two cases a naive reading
    /// gets wrong: a line past the end is *offered the last line*, not refused, because
    /// `Document::go_to_line` clamps anyway and a dialog that refuses what the command would have
    /// accepted is lying about the command; and a run of digits too long for a `u64` is a number
    /// past the end rather than gibberish, because that is what the user typed.
    #[test]
    fn the_go_to_box_reads_a_line_number_and_says_what_is_wrong_with_it() {
        assert_eq!(go_to_target("", 500), GoTo::Empty);
        assert_eq!(
            go_to_target("   ", 500),
            GoTo::Empty,
            "whitespace is nothing"
        );
        assert_eq!(go_to_target("42", 500), GoTo::At(42));
        assert_eq!(go_to_target("  42  ", 500), GoTo::At(42), "trimmed");
        assert_eq!(go_to_target("500", 500), GoTo::At(500), "the last line");
        assert_eq!(go_to_target("0", 500), GoTo::BelowFirst);
        assert_eq!(go_to_target("4x", 500), GoTo::NotANumber);
        assert_eq!(
            go_to_target("-3", 500),
            GoTo::NotANumber,
            "the sign is not a digit"
        );
        assert_eq!(go_to_target("501", 500), GoTo::Beyond(500));
        assert_eq!(
            go_to_target("99999999999999999999999999", 500),
            GoTo::Beyond(500),
            "too long for a u64 is still past the end, not gibberish"
        );

        assert_eq!(go_to_line_of(GoTo::At(42)), Some(42));
        assert_eq!(
            go_to_line_of(GoTo::Beyond(500)),
            Some(500),
            "Go jumps to the last line rather than doing nothing"
        );
        assert_eq!(
            go_to_line_of(GoTo::Beyond(0)),
            None,
            "an empty file has none"
        );
        assert_eq!(go_to_line_of(GoTo::Empty), None);
        assert_eq!(go_to_line_of(GoTo::NotANumber), None);
        assert_eq!(go_to_line_of(GoTo::BelowFirst), None);

        assert!(
            go_to_status(GoTo::Empty, 500).is_empty(),
            "an empty box is not an error"
        );
        assert!(
            go_to_status(GoTo::At(42), 500).is_empty(),
            "nor is a line that exists — a dialog that comments on every keystroke is not read"
        );
        assert!(go_to_status(GoTo::BelowFirst, 500).contains('1'));
        assert!(go_to_status(GoTo::Beyond(500), 500).contains("500"));
    }

    /// The field list shows the example's own text, so a row can be judged by reading it — and
    /// the token beside it is what that row will become in the pattern.
    #[test]
    fn the_format_field_rows_carry_the_examples_text_and_the_token_it_becomes() {
        let mut wizard = Wizard::from_example("2026-08-07 07:50:45 INFO hello world");
        let rows = format_field_rows(&wizard);
        assert!(!rows.is_empty(), "a proposal splits the line");
        assert!(
            rows.iter().any(|r| r.token == "<ts>"),
            "the timestamp is proposed"
        );
        for row in &rows {
            assert!(!row.text.is_empty(), "no field is empty");
            assert!(row.token.starts_with('<') && row.token.ends_with('>'));
        }
        wizard.set_role(0, Role::Discard).expect("role");
        let after = format_field_rows(&wizard);
        assert_eq!(after[0].role, "Ignore");
        assert_eq!(after[0].token, "<_>");
        assert_eq!(
            after[0].text, rows[0].text,
            "a role change does not move the span"
        );
    }

    /// A wizard from a pasted layout has no example, so it has no rows — an empty list, never a
    /// list of wrong ones.
    #[test]
    fn a_pasted_layout_has_no_field_rows() {
        let wizard = Wizard::from_layout(tailhawk_core::template::Language::Log4net, "%d %m");
        assert!(format_field_rows(&wizard).is_empty());
    }

    /// "Recognised as" says the language, or the hint, or why — and an **empty** box gets the
    /// hint rather than a refusal, because a box nobody has typed in has not failed at anything.
    #[test]
    fn the_recognised_line_hints_before_it_complains() {
        assert_eq!(recognised_label(""), IMPORT_HINT);
        assert_eq!(recognised_label("   \r\n "), IMPORT_HINT);
        assert_eq!(
            recognised_label("%date %level %logger %message"),
            tailhawk_core::wizard::language_label(tailhawk_core::template::Language::Log4net)
        );
        let refused = recognised_label("this is not a layout at all");
        assert!(
            refused != IMPORT_HINT && !refused.is_empty(),
            "an unrecognised paste says why: {refused}"
        );
    }

    /// A second layout is the second **of its own config file**, not of the list — the number
    /// becomes the definition's name, so numbering by the list index would call the only layout
    /// in the second file its own second.
    #[test]
    fn a_finding_is_numbered_within_its_own_config_file() {
        let found = |file: &str, template: &str| tailhawk_core::template::Found {
            language: tailhawk_core::template::Language::NLog,
            template: template.to_owned(),
            source: std::path::PathBuf::from(r"C:\dev\ndc\Api").join(file),
        };
        let all = [
            found("NLog.config", "${longdate}|${message}"),
            found("NLog.config", "${level}|${message}"),
            found("appsettings.json", "${logger}|${message}"),
        ];
        assert_eq!(nth_in_file(&all, 0), 0);
        assert_eq!(nth_in_file(&all, 1), 1, "the second layout of NLog.config");
        assert_eq!(
            nth_in_file(&all, 2),
            0,
            "the only layout of appsettings.json, not the list's third"
        );
        assert_eq!(nth_in_file(&all, 9), 0, "out of range is not a panic");
    }

    /// The findings list is read, not guessed at: each row carries the file, the language and the
    /// layout itself.
    #[test]
    fn the_import_findings_carry_the_file_the_language_and_the_layout() {
        let found = vec![tailhawk_core::template::Found {
            language: tailhawk_core::template::Language::NLog,
            template: "${longdate} ${level} ${message}".to_owned(),
            source: std::path::PathBuf::from(r"C:\app\config\nlog.config"),
        }];
        let rows = import_found_rows(&found);
        assert_eq!(rows[0].file, "nlog.config", "the file, not the whole path");
        assert_eq!(rows[0].language, "NLog layout");
        assert_eq!(rows[0].layout, "${longdate} ${level} ${message}");
        assert!(import_found_rows(&[]).is_empty());
    }

    /// The edit control counts UTF-16 units and the wizard counts UTF-8 bytes. On an ASCII line
    /// they agree, which is the trap; on a line with an em dash in it they do not, and every
    /// answer must still land on a character boundary.
    #[test]
    fn a_carets_position_becomes_a_byte_offset_on_a_character_boundary() {
        let ascii = "2026-08-07 INFO hello";
        for units in 0..=ascii.chars().count() {
            assert_eq!(byte_at_utf16(ascii, units), units, "ASCII counts alike");
        }
        let wide = "a — b 😀 c";
        for units in 0..=wide.encode_utf16().count() {
            let at = byte_at_utf16(wide, units);
            assert!(wide.is_char_boundary(at), "{units} landed mid-character");
        }
        assert_eq!(byte_at_utf16(wide, 0), 0);
        assert_eq!(
            byte_at_utf16(wide, 2),
            "a ".len(),
            "the em dash starts here"
        );
        assert_eq!(byte_at_utf16(wide, 3), "a — ".len() - 1);
        assert_eq!(
            byte_at_utf16(wide, 9_999),
            wide.len(),
            "past the end is the end"
        );
    }

    /// The status line above the preview is the whole readout: untested, uncompilable, or the
    /// match rate — and the untested case must not read as a failure.
    #[test]
    fn the_format_status_reads_as_progress_rather_than_failure() {
        assert!(format_status(None).contains("not tested yet"));
        let broken = Test {
            error: Some("no such token".to_owned()),
            ..Test::default()
        };
        assert_eq!(format_status(Some(&broken)), "no such token");
        let tested = Test {
            columns: vec!["ts".to_owned()],
            rows: vec![None, Some(vec![Some(0..4)])],
            matched: 1,
            error: None,
        };
        assert_eq!(format_status(Some(&tested)), "1 of 2 matched (50%)");
    }

    /// The preview turns the model's spans into the sample's own text, and keeps the unmatched
    /// rows as `None` so the dialog can show them for what they are.
    #[test]
    fn the_format_preview_cuts_each_sample_by_its_own_spans() {
        let samples = vec!["alpha beta".to_owned(), "nope".to_owned()];
        let test = Test {
            columns: vec!["one".to_owned(), "two".to_owned()],
            rows: vec![Some(vec![Some(0..5), Some(6..10)]), None],
            matched: 1,
            error: None,
        };
        let rows = format_preview(&test, &samples, 10);
        assert_eq!(
            rows[0].as_deref(),
            Some(["alpha".to_owned(), "beta".to_owned()].as_slice())
        );
        assert!(rows[1].is_none(), "an unmatched sample stays unmatched");
        assert_eq!(format_preview(&test, &samples, 1).len(), 1, "the cap holds");
    }

    /// No two controls of one dialog claim the same mnemonic — the rule the menus keep, for the
    /// same reason: the second claimant is unreachable by the key drawn under it. `Pa&ttern` and
    /// `&Test` both wanted `t`, and the pattern box is read-only, so it gave the letter up.
    ///
    /// **And no two share an id**, which was added on 2026-10-13 after the Sign-in URL field was
    /// given one `ID_S_FAULT` already held. Both halves are the same kind of fault: a control
    /// that cannot be reached by the thing that is supposed to reach it, with nothing on screen
    /// to say so.
    #[test]
    fn no_two_controls_of_a_dialog_share_a_mnemonic_or_an_id() {
        for (name, items) in [
            ("Define Format", format_dialog_items()),
            ("Import Layout", import_dialog_items()),
            ("Filter", filter_dialog_items()),
            ("Highlight rules", rules_dialog_items()),
            ("Filters", filters_dialog_items()),
            ("Go to line", goto_dialog_items(500)),
            ("Remote sources", sources_dialog_items()),
            ("Remote source", source_edit_items()),
            ("Tail", tail_edit_items()),
            ("New remote source", setup_items()),
            ("Applications", apps_dialog_items()),
            ("Select Columns", columns_dialog_items(false)),
            ("Select Columns, seen on", columns_dialog_items(true)),
        ] {
            let mut seen = Vec::new();
            for item in &items {
                let mut chars = item.text.chars().peekable();
                while let Some(c) = chars.next() {
                    if c != '&' {
                        continue;
                    }
                    match chars.peek() {
                        Some('&') => {
                            chars.next();
                        }
                        Some(m) => {
                            let m = m.to_ascii_lowercase();
                            assert!(
                                !seen.contains(&m),
                                "{name}: two controls claim '{m}' — the second is unreachable"
                            );
                            seen.push(m);
                            break;
                        }
                        None => break,
                    }
                }
            }
            assert!(
                !seen.is_empty(),
                "{name}: a dialog with no mnemonics at all"
            );

            // **No two controls may share an id, and this caught a live one.** Adding the Sign-in
            // URL field on 2026-10-13 gave it 220, which `ID_S_FAULT` already had. Nothing would
            // have failed to compile and nothing would have looked wrong on screen: `GetDlgItem`
            // answers with whichever control it finds first, so reading the sign-in URL would have
            // returned the fault line's text and writing a fault would have overwritten what the
            // reader had typed. A dialog's controls are addressed only by these numbers, so a
            // duplicate is invisible until the symptom is somewhere else entirely.
            let mut ids: Vec<u16> = items
                .iter()
                .map(|item| item.id)
                .filter(|id| *id != 0xFFFF)
                .collect();
            ids.sort_unstable();
            for pair in ids.windows(2) {
                assert_ne!(
                    pair[0], pair[1],
                    "{name}: two controls share id {} — GetDlgItem can only reach one",
                    pair[0]
                );
            }
        }
    }

    /// **The dialog filters are defined in shows the filters that are defined, and the verbs on
    /// them.**
    ///
    /// The owner asked for a filter, got a form holding that one filter, and said so: *"the filter
    /// dialog does not show me a list of filters, and no way to delete, edit or activate/deactivate
    /// them"*. All four are controls here — a report list, Remove, an Enabled box and Edit….
    ///
    /// **What this does not see** is whether any of them is wired: a verb with no `WM_COMMAND` arm
    /// would still pass. That the route he took now arrives here at all is
    /// `every_way_of_asking_for_a_filter_opens_the_list_of_them`'s to assert, in `main.rs`.
    #[test]
    fn the_filters_dialog_lists_the_filters_and_the_verbs_on_them() {
        let items = filters_dialog_items();
        let at = |id: u16| {
            items
                .iter()
                .find(|i| i.id == id)
                .unwrap_or_else(|| panic!("the dialog has no control {id}"))
        };

        assert!(
            matches!(at(ID_V_LIST).class, Class::Named("SysListView32")),
            "the filters in force are a list, not an absence"
        );
        assert!(
            at(ID_V_LIST).style & LVS_REPORT != 0,
            "in report mode, because what a filter is reads in columns beside its text"
        );
        for (id, what) in [
            (ID_V_REMOVE, "delete"),
            (ID_V_EDIT, "edit"),
            (ID_V_ENABLED, "activate/deactivate"),
            (ID_V_REMOVE_ALL, "clear the list"),
            (ID_V_UP, "move up"),
            (ID_V_DOWN, "move down"),
            (ID_V_CASE, "say case matters"),
            (ID_V_REGEX, "say it is a regular expression"),
            (ID_V_ON_INCLUDE, "turn every include filter on"),
            (ID_V_ON_EXCLUDE, "turn every exclude filter on"),
            (ID_V_ALL, "match every include filter"),
            (ID_V_ANY, "match any include filter"),
            (ID_V_OFF_INCLUDE, "turn every include filter off"),
            (ID_V_OFF_EXCLUDE, "turn every exclude filter off"),
        ] {
            assert!(matches!(at(id).class, Class::Button), "no way to {what}");
        }
        const BS_AUTORADIOBUTTON: u32 = 0x0009;
        for id in [ID_V_ALL, ID_V_ANY] {
            assert!(
                at(id).style & BS_AUTORADIOBUTTON != 0,
                "the rule is a choice between two, not a button"
            );
        }

        // §7.1 keeps a disabled filter's place *and* its text rather than dropping it, so "off"
        // has to be something a row can read — which is the check box in the first column.
        use tailhawk_core::filter::{Chip, Chips, Polarity};
        let chip = |text: &str, polarity| Chip::parse(text, polarity).expect("a word parses");
        let editor = tailhawk_core::filter::Editor::open(&Chips {
            chips: vec![
                chip("keep", Polarity::Include),
                chip("/drop/", Polarity::Exclude),
                chip("level >= Warning", Polarity::Include),
            ],
            combine: Default::default(),
        });
        let rows = filter_row_cells(&editor);
        assert_eq!(rows.len(), 3, "one row per filter");
        assert_eq!(rows[0], ["keep", "No", "No", "Include"]);
        assert_eq!(
            rows[1],
            ["/drop/", "Yes", "Yes", "Exclude"],
            "a regex with no i flag is case-sensitive, and the row says both"
        );
        assert_eq!(
            rows[2],
            ["level >= Warning", "—", "—", "Include"],
            "a comparison is neither, and says so rather than answering No twice"
        );
    }

    /// **A filter that is off is drawn dim, and one that is on is left alone.**
    ///
    /// The conversation's shape is the part worth pinning: answer the first stage with "tell me
    /// about items" or no item stage ever arrives, and answer a row that is on with *nothing*
    /// rather than with the list's own colour — which would be a colour claimed rather than
    /// inherited, and wrong the moment the theme changes under it.
    #[test]
    fn a_filter_that_is_off_is_drawn_dim() {
        const DIM: u32 = 0x0080_8080;
        let enabled = [true, false];
        assert!(
            matches!(
                filters_dim_for(CDDS_PREPAINT, 0, &enabled, DIM),
                Swatch::Items
            ),
            "without this the item stage never arrives"
        );
        assert!(matches!(
            filters_dim_for(CDDS_ITEMPREPAINT, 0, &enabled, DIM),
            Swatch::Leave
        ));
        assert!(matches!(
            filters_dim_for(CDDS_ITEMPREPAINT, 1, &enabled, DIM),
            Swatch::Tint(Some(DIM), None)
        ));
        // A row the model does not have is the list and the editor disagreeing for one message,
        // which happens on every removal. It is not a disabled filter.
        assert!(matches!(
            filters_dim_for(CDDS_ITEMPREPAINT, 9, &enabled, DIM),
            Swatch::Leave
        ));
    }

    /// **Every control of the Filters dialog is inside it, and no two are on top of each other.**
    ///
    /// Hand-placed dialog units are checked by nothing else here, and the two ways to get them
    /// wrong are both silent: a control past the template's own width or height is simply not
    /// drawn, and two that overlap paint over each other in creation order, so the one underneath
    /// is unreachable by the mouse while still being there for the keyboard. This dialog is laid
    /// out in a single row of numbers and is the one worth pinning — the option row had to be
    /// moved to the left edge because `Regular expression` and a radio pair did not fit beside a
    /// label, and nothing but arithmetic said so.
    #[test]
    fn the_filters_dialog_fits_inside_itself() {
        let items = filters_dialog_items();
        for item in &items {
            assert!(
                item.x >= 0 && item.y >= 0,
                "{:?} starts outside the dialog at ({}, {})",
                item.text,
                item.x,
                item.y
            );
            assert!(
                item.x + item.w <= V_DIALOG_W,
                "{:?} runs past the right edge: {} + {} > {V_DIALOG_W}",
                item.text,
                item.x,
                item.w
            );
            assert!(
                item.y + item.h <= V_DIALOG_H,
                "{:?} runs past the bottom: {} + {} > {V_DIALOG_H}",
                item.text,
                item.y,
                item.h
            );
        }
        for (i, a) in items.iter().enumerate() {
            for b in items.iter().skip(i + 1) {
                let apart =
                    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(
                    apart,
                    "{:?} and {:?} overlap: ({}, {}, {}, {}) and ({}, {}, {}, {})",
                    a.text, b.text, a.x, a.y, a.w, a.h, b.x, b.y, b.w, b.h
                );
            }
        }
    }

    /// **Every control of the guided setup is inside it and none overlaps another** — and the
    /// pages may overlap *each other*, which is the whole point of one dialog with four of them.
    ///
    /// So this checks the two things that still hold: nothing escapes the dialog, and no two
    /// controls **of the same page** collide. A page's controls sharing a rectangle with another
    /// page's is how the pages stack.
    #[test]
    fn every_page_of_the_guided_setup_fits_inside_it() {
        use tailhawk_core::sourcesetup::{Mode, Step};
        let items = setup_items();
        for item in &items {
            assert!(
                item.x >= 0 && item.y >= 0,
                "{:?} starts outside the dialog",
                item.text
            );
            assert!(
                item.x + item.w <= G_DIALOG_W,
                "{:?} runs past the right edge: {} + {} > {G_DIALOG_W}",
                item.text,
                item.x,
                item.w
            );
            assert!(
                item.y + item.h <= G_DIALOG_H,
                "{:?} runs past the bottom: {} + {} > {G_DIALOG_H}",
                item.text,
                item.y,
                item.h
            );
        }
        // The chrome every page shares, plus each page's own controls, checked page by page.
        let chrome = [
            ID_G_HEADING,
            ID_G_COUNTER,
            ID_G_FAULT,
            ID_G_BACK,
            ID_G_NEXT,
            ID_G_MANUAL,
            IDCANCEL,
        ];
        // **Every page in every mode**, because the mode decides what the credential page holds:
        // only a client-secret source has a Secret box, so checking one mode would leave the other
        // layout unchecked.
        for (step, mode) in [
            Step::Server,
            Step::HowToSignIn,
            Step::Credential,
            Step::Ready,
        ]
        .into_iter()
        .flat_map(|s| [Mode::SignIn, Mode::ClientSecret, Mode::Open].map(|m| (s, m)))
        {
            let on_screen: Vec<&Item> = items
                .iter()
                .filter(|i| {
                    chrome.contains(&i.id) || setup_page_controls(step, mode).contains(&i.id)
                })
                .collect();
            // **A combo box's template height is the height of its *dropped list*, not of the
            // control.** `DLGITEMTEMPLATE`'s `cy` for `CBS_DROPDOWNLIST` is what the thing covers
            // when it is open, and the closed control is one line — so comparing the stated
            // height would report every combo as sitting on whatever is beneath it, which is how
            // this test failed the first time it ran.
            let closed = |i: &Item| match i.class {
                Class::ComboBox => 12,
                _ => i.h,
            };
            for (n, a) in on_screen.iter().enumerate() {
                for b in on_screen.iter().skip(n + 1) {
                    let apart = a.x + a.w <= b.x
                        || b.x + b.w <= a.x
                        || a.y + closed(a) <= b.y
                        || b.y + closed(b) <= a.y;
                    assert!(apart, "on {step:?}, {:?} overlaps {:?}", a.text, b.text);
                }
            }
        }
    }

    /// **Every page owns at least one control, no control belongs to two pages of one mode, and
    /// every control of the dialog is accounted for.**
    ///
    /// A page that owns nothing is a page that draws its heading over the last one's fields, since
    /// `setup_draw` only hides what it is told about; a control claimed by two pages is one that
    /// never gets hidden between them. Neither is visible in a geometry check.
    ///
    /// The third assertion is the one a review had to find by reading, on 2026-10-22, because
    /// nothing tied `setup_items` to the tables: a **new** control named in neither
    /// `setup_page_controls` nor `G_PAGE_ANY` satisfied both of the other two and was simply
    /// visible on every page. The chrome is the only thing allowed to be unclaimed, and it is
    /// listed rather than inferred so that adding to it is a decision.
    #[test]
    fn each_page_of_the_guided_setup_owns_its_own_controls() {
        use tailhawk_core::sourcesetup::{Mode, Step};
        let pages = [
            Step::Server,
            Step::HowToSignIn,
            Step::Credential,
            Step::Ready,
        ];
        // Per mode, because the credential page's controls depend on it: a claim is only a double
        // claim if one *reader* could meet both pages, and a reader is in one mode at a time.
        let mut claimed_anywhere: Vec<u16> = Vec::new();
        for mode in [Mode::SignIn, Mode::ClientSecret, Mode::Open] {
            let mut claimed: Vec<u16> = Vec::new();
            for step in pages {
                let mine = setup_page_controls(step, mode);
                assert!(!mine.is_empty(), "{step:?} in {mode:?} owns no controls");
                for id in mine {
                    assert!(
                        !claimed.contains(id),
                        "control {id} is claimed by {step:?} and by an earlier page, in {mode:?}"
                    );
                    claimed.push(*id);
                    if !claimed_anywhere.contains(id) {
                        claimed_anywhere.push(*id);
                    }
                }
            }
            // **And `G_PAGE_ANY` covers every one of them**, because it is what `setup_draw` hides:
            // a control missing from it is one that is shown once and never hidden again.
            for id in &claimed {
                assert!(
                    G_PAGE_ANY.contains(id),
                    "control {id} belongs to a page but is not in G_PAGE_ANY, so it is never hidden"
                );
            }
        }
        for id in G_PAGE_ANY {
            assert!(
                claimed_anywhere.contains(&id),
                "G_PAGE_ANY names control {id}, which no page owns in any mode"
            );
        }

        // **Nothing in the dialog is unaccounted for.** The secret box is on this list through
        // `Mode::ClientSecret` alone, which is the point of that mode being an argument.
        let chrome = [
            ID_G_HEADING,
            ID_G_COUNTER,
            ID_G_FAULT,
            ID_G_BACK,
            ID_G_NEXT,
            ID_G_MANUAL,
            IDCANCEL,
        ];
        for item in setup_items() {
            assert!(
                chrome.contains(&item.id) || claimed_anywhere.contains(&item.id),
                "{:?} (id {}) belongs to no page and is not chrome, so it shows on every page",
                item.text,
                item.id
            );
        }
    }

    /// **No page is a dead end.**
    ///
    /// `blocking(Step::HowToSignIn)` refuses **Next** when a sign-in has no token URL, and the
    /// wizard has no token-URL box — so a Loki whose identity server is not discoverable had no
    /// honest way through at all: Cancel, or *No sign-in needed*, which builds an unauthenticated
    /// source against a server that has just answered 401. The owner asked for this case when he
    /// asked for discovery — *"there should probably be an avanced option for scnarios that just
    /// dont work on the automatic discovery pattern"* — and chose its shape on 2026-10-22: *"go with
    /// the explicit set it up myself"*.
    ///
    /// **So the escape is chrome**, and that is the thing worth a test. It is in the dialog once, it
    /// is on every page, and it is therefore *absent* from `G_PAGE_ANY` — the list `setup_draw`
    /// hides. An escape owned by a page would be hidden by every page that did not claim it,
    /// starting with the one that needs it most.
    #[test]
    fn no_page_of_the_guided_setup_is_a_dead_end() {
        use tailhawk_core::sourcesetup::{Mode, Step};
        let items = setup_items();
        let escape: Vec<&Item> = items.iter().filter(|i| i.id == ID_G_MANUAL).collect();
        assert_eq!(
            escape.len(),
            1,
            "the way out to the form is in the dialog exactly once"
        );
        assert!(
            !G_PAGE_ANY.contains(&ID_G_MANUAL),
            "the escape is chrome: in G_PAGE_ANY it would be hidden by every page not claiming it"
        );
        for mode in [Mode::SignIn, Mode::ClientSecret, Mode::Open] {
            for step in [
                Step::Server,
                Step::HowToSignIn,
                Step::Credential,
                Step::Ready,
            ] {
                assert!(
                    !setup_page_controls(step, mode).contains(&ID_G_MANUAL),
                    "{step:?} in {mode:?} claims the escape, so it is a page control after all"
                );
            }
        }
        assert!(
            escape[0].text.contains('&'),
            "and it is reachable from the keyboard like every other button"
        );
    }

    /// **A browser sign-in is never shown the secret box**, which is the owner's own question about
    /// the form this wizard replaced: *"I am also wondering why there is still a field for secret
    /// when we dont need it"*. `Mode::SignIn` reaches the credential page — it needs a client id —
    /// so the page has to know the mode, and before 2026-10-22 it did not.
    #[test]
    fn only_a_client_secret_source_is_asked_for_a_secret() {
        use tailhawk_core::sourcesetup::{Mode, Step};
        let secret = [ID_G_L_SECRET, ID_G_SECRET];
        let shown = |mode| {
            setup_page_controls(Step::Credential, mode)
                .iter()
                .any(|id| secret.contains(id))
        };
        assert!(shown(Mode::ClientSecret), "the one path with a secret");
        assert!(
            !shown(Mode::SignIn),
            "a browser sign-in exchanges a code, never a secret"
        );
        assert!(!shown(Mode::Open), "and this path has no credential at all");
        // The client id is on that page in every mode that reaches it, which is what makes the
        // page worth showing at all.
        for mode in [Mode::SignIn, Mode::ClientSecret] {
            assert!(
                setup_page_controls(Step::Credential, mode).contains(&ID_G_CLIENT),
                "{mode:?} needs a client id"
            );
        }
    }

    /// **Every control of the tail editor is inside it and none overlaps another.**
    ///
    /// The sibling of [`the_sources_dialog_fits_inside_itself`], and written with it rather than
    /// after a screenshot: the source editor's buttons were drawn over its Secret row and clipped
    /// by its bottom edge on 2026-10-21, which is what a dialog laid out in constants does when
    /// nothing checks the arithmetic. Windows draws a control past the bottom edge as nothing at
    /// all and says nothing about it.
    #[test]
    fn the_tail_editor_fits_inside_itself() {
        let items = tail_edit_items();
        for item in &items {
            assert!(
                item.x >= 0 && item.y >= 0,
                "{:?} starts outside the dialog at ({}, {})",
                item.text,
                item.x,
                item.y
            );
            assert!(
                item.x + item.w <= T_DIALOG_W,
                "{:?} runs past the right edge: {} + {} > {T_DIALOG_W}",
                item.text,
                item.x,
                item.w
            );
            assert!(
                item.y + item.h <= T_DIALOG_H,
                "{:?} runs past the bottom: {} + {} > {T_DIALOG_H}",
                item.text,
                item.y,
                item.h
            );
        }
        for (i, a) in items.iter().enumerate() {
            for b in items.iter().skip(i + 1) {
                let apart =
                    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(apart, "{:?} overlaps {:?}", a.text, b.text);
            }
        }
    }

    /// **The tail editor asks for a name and a selector, and states the server.** Which source a
    /// tail reads is the row the reader came from — a combo box here would be a question they have
    /// already answered — so it is a static, and this asserts it: an edit box in that slot is an
    /// invitation to retype a name that keys a credential.
    #[test]
    fn the_tail_editor_states_its_source_and_edits_only_the_two_fields() {
        let items = tail_edit_items();
        let at = |id: u16| {
            items
                .iter()
                .find(|i| i.id == id)
                .unwrap_or_else(|| panic!("the tail editor has no control {id}"))
        };
        assert!(
            matches!(at(ID_T_SOURCE).class, Class::Static),
            "the server is said, not asked"
        );
        assert!(matches!(at(ID_T_NAME).class, Class::Edit));
        assert!(matches!(at(ID_T_QUERY).class, Class::Edit));
        assert!(matches!(at(ID_T_CHOOSE).class, Class::Button));
        assert!(matches!(at(ID_T_FAULT).class, Class::Static));
        // **And nothing of the connection is on it.** A tail editor with a URL or a client id on it
        // would be the one-entry-per-view shape coming back through the dialog.
        for id in [ID_E_URL, ID_E_TOKEN, ID_E_AUTH, ID_E_CLIENT, ID_E_SECRET] {
            assert!(
                !items.iter().any(|i| i.id == id),
                "control {id} belongs to the source, not to a view of it"
            );
        }
    }

    /// **The source editor is the connection and nothing else.** `Shows:` and `Choose…` were on it
    /// while one entry was a connection and a view at once; a selector and a list of applications
    /// are what a *tail* is, and a source editor still carrying them would let a reader configure
    /// a view on the screen that keys the credential — which is how one Loki came to have three.
    #[test]
    fn the_source_editor_carries_no_view_of_the_server() {
        let items = source_edit_items();
        for id in [ID_T_QUERY, ID_T_CHOOSE, ID_T_SOURCE] {
            assert!(
                !items.iter().any(|i| i.id == id),
                "control {id} belongs to a tail, not to the connection"
            );
        }
        for id in [ID_E_NAME, ID_E_URL, ID_E_SETUP, ID_E_SECRET] {
            assert!(
                items.iter().any(|i| i.id == id),
                "and the connection's own control {id} is still there"
            );
        }
    }

    /// **The tree, its five verbs and Close — and the tree is a tree.** A `SysListView32` here
    /// would be the flat list the owner replaced, and it would compile: the fill would put every
    /// source and every tail on one level with nothing saying which read what.
    #[test]
    fn the_sources_dialog_is_a_tree_with_a_verb_for_each_kind_of_row() {
        let items = sources_dialog_items();
        let tree = items
            .iter()
            .find(|i| i.id == ID_S_TREE)
            .expect("the tree is there");
        assert!(
            matches!(tree.class, Class::Named("SysTreeView32")),
            "{:?}",
            tree.class
        );
        for id in [ID_S_NEW, ID_S_ADD_TAIL, ID_S_EDIT, ID_S_CLONE, ID_S_REMOVE] {
            assert!(items.iter().any(|i| i.id == id), "verb {id} is missing");
        }
        assert!(
            items.iter().any(|i| i.id == IDCANCEL),
            "and the one way out"
        );
        // **No fields.** The owner rejected the form that had them: *"I dont really understand the
        // screen you have created, the discover button is just sitting there, and all the fields
        // next to it."*
        assert!(
            !items.iter().any(|i| matches!(i.class, Class::Edit)),
            "this dialog is the tree and its verbs; everything a row *is* belongs to its own screen"
        );
    }

    /// **Each verb's label fits inside its button**, which is a thing no geometry test can see:
    /// `the_sources_dialog_fits_inside_itself` checks that control *rectangles* stay inside the
    /// dialog and clear of each other, and knows nothing about the text drawn in them.
    ///
    /// **This guards a future label, and it has never caught a real one.** It was written on
    /// 2026-10-22 for an ellipsis that looked clipped in a screenshot and was not — see
    /// [`S_VERB_W`] — and the per-character constant was first set to five *specifically so the
    /// test would fail on the layout being replaced*. That is tuning a test until a non-defect
    /// trips it, which is the inverse of a mutation check and leaves coverage claimed for
    /// something that was never there. The constant is back to four, which is what a dialog unit
    /// means: a quarter of the font's average character width, by definition.
    ///
    /// So what it is for is the honest, smaller thing — a seventh verb, longer than these six,
    /// added without the column being widened for it.
    #[test]
    fn every_verb_label_fits_in_its_button() {
        for item in sources_dialog_items() {
            if !matches!(item.class, Class::Button) {
                continue;
            }
            let drawn = item.text.replace("&&", "\u{1}").replace('&', "");
            let needed = drawn.chars().count() as i16 * 4 + 14;
            assert!(
                needed <= item.w,
                "{:?} needs about {needed} units and its button is {}",
                item.text,
                item.w
            );
        }
    }

    /// **Every control of the Remote sources dialog is inside it and none overlaps another.** The
    /// dialog gained an Applications row on 2026-10-21 and everything below it moved down 16 units;
    /// a height left at its old value would have put the fault line and both buttons past the
    /// bottom edge, where Windows draws nothing at all and says nothing about it. The filters
    /// dialog has had this test since it was built — this is the same one, for the dialog that had
    /// not got it. Ids are not checked here: `no_two_controls_of_a_dialog_share_a_mnemonic_or_an_id`
    /// already does that for all nine dialogs, and it is what caught `&Clone` taking the letter
    /// `&Client id` had.
    #[test]
    fn the_sources_dialog_fits_inside_itself() {
        let items = sources_dialog_items();
        for item in &items {
            assert!(
                item.x >= 0 && item.y >= 0,
                "{:?} starts outside the dialog at ({}, {})",
                item.text,
                item.x,
                item.y
            );
            assert!(
                item.x + item.w <= S_DIALOG_W,
                "{:?} runs past the right edge: {} + {} > {S_DIALOG_W}",
                item.text,
                item.x,
                item.w
            );
            assert!(
                item.y + item.h <= S_DIALOG_H,
                "{:?} runs past the bottom: {} + {} > {S_DIALOG_H}",
                item.text,
                item.y,
                item.h
            );
        }
        for (i, a) in items.iter().enumerate() {
            for b in items.iter().skip(i + 1) {
                let apart =
                    a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y;
                assert!(
                    apart,
                    "{:?} and {:?} overlap: ({}, {}, {}, {}) and ({}, {}, {}, {})",
                    a.text, b.text, a.x, a.y, a.w, a.h, b.x, b.y, b.w, b.h
                );
            }
        }
    }

    /// **An answer that arrived about a URL the reader has since changed names that URL.** It is
    /// still said, because they asked for it; what it must not do is read as a verdict on what is
    /// in the box now. The fields are not written in that case either — see `Probed::asked`, and
    /// the defect it exists for: endpoints discovered for one source being committed to another by
    /// `sources_read` because the reader clicked the list while six probes were in flight.
    #[test]
    fn a_verdict_about_a_url_that_has_changed_says_which_url() {
        assert_eq!(
            said_about("Reached it.", "https://x/loki", true),
            "Reached it.",
            "the URL is still the one being asked about, so the sentence stands alone"
        );
        assert_eq!(
            said_about("Reached it.", "https://x/loki", false),
            "Reached it. (about https://x/loki — no longer the URL above.)"
        );
    }

    /// What a control actually occupies on screen.
    ///
    /// **A combo box is measured closed.** Its template height is the *dropped* extent — the filter
    /// dialog declares its own as 90 units for a control that draws 14 — so taking it at face value
    /// would call every combo in this product an overlap with whatever is under it.
    fn height_of(item: &Item) -> i16 {
        match item.class {
            Class::ComboBox => 14,
            _ => item.h,
        }
    }

    /// **Every field has a box on the form, every box leads back to its field, and every row that
    /// moves has a label it can move.**
    ///
    /// The help line and the tooltips both go through `e_controls_of`, and a field whose id is not
    /// in the template fails *silently*: no tooltip appears, which looks exactly like a tooltip
    /// that has not been hovered, and the help line stays on whatever it last said. Nothing on
    /// screen would show it.
    ///
    /// The last assertion is the one with teeth. A mode-dependent row is moved into its slot by
    /// `source_edit_layout`, and `GetDlgItem` cannot find a control whose id is `0xFFFF` — so a
    /// label left as the shared `IDC_STATIC` would stay where the template put it while its box
    /// moved out from under it.
    #[test]
    fn every_field_of_the_source_editor_has_a_box_and_an_explanation() {
        use tailhawk_core::sourcesetup::{signing_fields, Field, Mode};
        let items = source_edit_items();
        for field in Field::ALL {
            let (label, box_) = e_controls_of(field);
            assert!(
                items.iter().any(|i| i.id == box_),
                "{field:?} has no box on the form, so its help is unreachable"
            );
            assert_eq!(
                e_field_of(box_),
                Some(field),
                "{field:?}'s box does not lead back to it, so the help line cannot name it"
            );
            if label != 0xFFFF {
                assert!(
                    items.iter().any(|i| i.id == label),
                    "{field:?}'s label id is not in the template"
                );
                assert!(
                    items
                        .iter()
                        .any(|i| i.id == label && i.text == field.label()),
                    "{field:?}'s label on screen is not the one the field declares"
                );
            }
        }
        for mode in [Mode::SignIn, Mode::ClientSecret, Mode::Open] {
            for field in signing_fields(mode) {
                assert_ne!(
                    e_controls_of(*field).0,
                    0xFFFF,
                    "{field:?} is moved into a slot, so its label needs an id of its own"
                );
            }
        }
    }

    /// **The one-source editor fits, each group holds its own rows, and nothing collides with
    /// anything it can be on screen beside.**
    ///
    /// Three kinds of thing make a plain pairwise check wrong here, and naming them is most of the
    /// value of this test:
    ///
    /// * **A group box contains its rows**, so it overlaps every one of them by design. It is a
    ///   container, and what is worth asserting of it is containment rather than separation.
    /// * **`ID_E_NO_SIGNIN` sits on the first slot**, because it is what that slot says when the
    ///   mode has no boxes at all. It and the rows are never both up.
    /// * **The mode-dependent rows move.** The template gives each one its own line so that this
    ///   walk means something; at runtime they are compacted upwards into [`E_SLOTS`] slots, which
    ///   only ever moves a row onto a line this test has already cleared.
    ///
    /// It replaces a test of the `Advanced` fold's two heights, which went when the fold did.
    #[test]
    fn the_source_editor_fits_and_each_group_holds_its_rows() {
        let items = source_edit_items();
        let groups = [ID_E_SERVER_GROUP, ID_E_MODE_GROUP];
        let rows = [
            ID_E_L_TOKEN,
            ID_E_TOKEN,
            ID_E_L_AUTH,
            ID_E_AUTH,
            ID_E_L_CLIENT,
            ID_E_CLIENT,
            ID_E_L_SECRET,
            ID_E_SECRET,
            ID_E_L_SCOPE,
            ID_E_SCOPE,
        ];
        for item in &items {
            assert!(item.x >= 0 && item.y >= 0, "{:?} starts outside", item.text);
            assert!(
                item.x + item.w <= E_DIALOG_W,
                "{:?} runs past the right edge",
                item.text
            );
            assert!(
                item.y + height_of(item) <= E_DIALOG_H,
                "{:?} runs past the bottom: {} + {} > {E_DIALOG_H}",
                item.text,
                item.y,
                height_of(item)
            );
        }

        // Everything that is not a container, with the mutually exclusive sentence held back.
        let laid_out: Vec<&Item> = items
            .iter()
            .filter(|i| !groups.contains(&i.id) && i.id != ID_E_NO_SIGNIN)
            .collect();
        for (n, a) in laid_out.iter().enumerate() {
            for b in laid_out.iter().skip(n + 1) {
                let apart = a.x + a.w <= b.x
                    || b.x + b.w <= a.x
                    || a.y + height_of(a) <= b.y
                    || b.y + height_of(b) <= a.y;
                assert!(apart, "{:?} and {:?} overlap", a.text, b.text);
            }
        }
        // The stand-in sentence may share a slot with a row, and with nothing else.
        let says = items
            .iter()
            .find(|i| i.id == ID_E_NO_SIGNIN)
            .expect("the sign-in group says something when it has no boxes");
        for other in laid_out.iter().filter(|i| !rows.contains(&i.id)) {
            let apart = says.x + says.w <= other.x
                || other.x + other.w <= says.x
                || says.y + says.h <= other.y
                || other.y + height_of(other) <= says.y;
            assert!(
                apart,
                "the no-sign-in sentence overlaps {:?}, which is not a row it stands in for",
                other.text
            );
        }

        // **Each group contains every row that belongs to it.** A row drawn outside its group box
        // is exactly what the groups exist to stop the reader having to puzzle out.
        for group in groups {
            let at = items
                .iter()
                .find(|i| i.id == group)
                .expect("the group box is in the template");
            let mine: Vec<&&Item> = laid_out
                .iter()
                .filter(|i| i.y >= at.y && i.y < at.y + at.h)
                .collect();
            assert!(!mine.is_empty(), "{:?} holds nothing", at.text);
            for row in mine {
                assert!(
                    row.y + height_of(row) <= at.y + at.h && row.x >= at.x,
                    "{:?} is not inside {:?}",
                    row.text,
                    at.text
                );
            }
        }

        // **The help line clears both groups.** The slots fitting inside the sign-in group, and
        // the help line clearing the buttons, are both comparisons of constants and are asserted
        // at compile time beside the constants themselves.
        for group in groups {
            let at = items.iter().find(|i| i.id == group).unwrap();
            assert!(
                at.y + at.h <= E_HELP_Y,
                "{:?} runs into the help line",
                at.text
            );
        }
    }

    /// The Filter dialog reads down one left edge. Every labelled field starts in the same column
    /// and every full-width one ends at the same right edge — the owner saw the Expression box
    /// step sideways from the Value box above it, which is what a shared column is for.
    #[test]
    fn the_filter_dialogs_fields_share_one_column_and_one_right_edge() {
        let items = filter_dialog_items();
        let at = |id: u16| items.iter().find(|i| i.id == id).expect("control present");
        for id in [ID_F_SCOPE, ID_F_VALUE, ID_F_REGEX, ID_F_TEMPLATE, ID_F_EXPR] {
            assert_eq!(
                at(id).x,
                F_FIELD_X,
                "control {id} starts outside the field column"
            );
        }
        for id in [
            ID_F_VALUE,
            ID_F_TEMPLATE,
            ID_F_EXPR,
            ID_F_OP,
            ID_F_STATUS,
            ID_F_QUOTE,
        ] {
            let it = at(id);
            assert_eq!(it.x + it.w, F_RIGHT, "control {id} ends off the right edge");
        }
        for id in [ID_F_SCOPE, ID_F_VALUE, ID_F_TEMPLATE, ID_F_EXPR] {
            assert!(
                at(id).x >= F_LABEL_X + F_LABEL_W,
                "control {id} overlaps its label"
            );
        }
    }

    /// The header carries the item count where Windows reads it, and the title where the caption
    /// draws it — a miscount here is a dialog that silently shows fewer controls than it has.
    #[test]
    fn the_template_header_counts_its_items_and_names_the_font() {
        let t = template("Preferences", 217, 86, &two_items());
        assert_eq!(t[4], 2, "cdit is the fifth word");
        assert_eq!(t[7], 217_u16, "cx");
        assert_eq!(t[8], 86, "cy");
        let words: Vec<u16> = "Preferences".encode_utf16().collect();
        assert_eq!(&t[11..11 + words.len()], &words[..], "the caption");
        let face: Vec<u16> = "MS Shell Dlg".encode_utf16().collect();
        let at = (0..t.len() - face.len())
            .find(|&i| t[i..i + face.len()] == face[..])
            .expect("the DS_SETFONT face is present");
        assert_eq!(t[at - 1], 8, "eight point, the word before the face");
    }

    /// Every item begins on a DWORD boundary — the alignment rule whose violation Windows answers
    /// with a dialog that simply does not open. And a class is written one of two ways: the
    /// `0xFFFF` marker and an ordinal for the pre-defined four, the **name** for anything else,
    /// which is one word shorter or longer and therefore moves everything after it.
    #[test]
    fn every_item_is_dword_aligned_and_carries_its_class_ordinal_or_name() {
        let mut synthetic = two_items();
        synthetic.push(Item::new(
            Class::Named("SysListView32"),
            "",
            200,
            (7, 20, 80, 40),
            0,
        ));
        // **The real dialogs are walked too, not only a made-up pair.** A template Windows will
        // not open fails silently — `DialogBoxIndirectParamW` returns and nothing appears — so
        // the shape of every template the app actually ships is checked here, where a miscount is
        // an assertion rather than a dialog that never comes up.
        for (name, items) in [
            ("synthetic", synthetic),
            ("Define Format", format_dialog_items()),
            ("Import Layout", import_dialog_items()),
            ("Filter", filter_dialog_items()),
            ("Highlight rules", rules_dialog_items()),
            ("Go to line", goto_dialog_items(500)),
            ("Remote sources", sources_dialog_items()),
            ("Remote source", source_edit_items()),
            ("Tail", tail_edit_items()),
            ("New remote source", setup_items()),
            ("Applications", apps_dialog_items()),
            ("Select Columns", columns_dialog_items(false)),
            ("Select Columns, seen on", columns_dialog_items(true)),
        ] {
            let t = template("x", 100, 100, &items);
            // Walk the template the way Windows does: header, then aligned items.
            let mut at = 9; // style, exstyle, cdit, x, y, cx, cy
            at += 2; // no menu, standard class — one ordinal word each
            at += "x".encode_utf16().count() + 1; // caption
            at += 1; // point size
            at += "MS Shell Dlg".encode_utf16().count() + 1;
            assert_eq!(t[4], items.len() as u16, "{name}: cdit counts the items");
            for item in &items {
                if at % 2 == 1 {
                    at += 1;
                }
                assert_eq!(at % 2, 0, "{name}: item starts on a DWORD boundary");
                let style = u32::from(t[at]) | (u32::from(t[at + 1]) << 16);
                assert_eq!(
                    style & 0x5000_0000,
                    0x5000_0000,
                    "{name}: WS_CHILD | WS_VISIBLE on every control"
                );
                assert_eq!(t[at + 8], item.id);
                at += 9;
                match item.class {
                    Class::Named(class) => {
                        let wide: Vec<u16> = class.encode_utf16().collect();
                        assert_eq!(&t[at..at + wide.len()], &wide[..], "{name}: class by name");
                        assert_eq!(t[at + wide.len()], 0, "{name}: and NUL-terminated");
                        at += wide.len() + 1;
                    }
                    other => {
                        assert_eq!(t[at], 0xFFFF, "{name}: ordinal class marker");
                        assert_eq!(t[at + 1], other.ordinal().expect("an ordinal class"));
                        at += 2;
                    }
                }
                at += item.text.encode_utf16().count() + 1;
                assert_eq!(t[at], 0, "{name}: no creation data");
                at += 1;
            }
            assert_eq!(
                at,
                t.len(),
                "{name}: the walk consumed exactly the template"
            );
        }
    }

    /// The flattening the keymap dialog shows: headings, tabbed rows, CRLF line ends.
    #[test]
    fn the_keymap_text_carries_every_binding_under_its_heading() {
        let sheet = KeymapSheet {
            title: "Keyboard map".into(),
            sections: vec![
                KeymapSection {
                    heading: "Moving".into(),
                    rows: vec![KeymapRow {
                        keys: "Ctrl+End".into(),
                        what: "End of document".into(),
                    }],
                },
                KeymapSection {
                    heading: "Finding".into(),
                    rows: vec![KeymapRow {
                        keys: "Ctrl+F".into(),
                        what: "Find".into(),
                    }],
                },
            ],
        };
        let text = keymap_text(&sheet);
        assert!(text.contains("Moving\r\n"));
        assert!(text.contains("Ctrl+End\tEnd of document\r\n"));
        assert!(text.contains("\r\nFinding\r\n"));
        assert!(text.contains("Ctrl+F\tFind\r\n"));
        assert!(
            !text.contains("\n\n"),
            "blank lines are CRLF too, or the edit control draws boxes"
        );
    }

    /// The Filter dialog's composition, row by row: every structured choice must round-trip
    /// through `Chip::parse`, or the dialog would write expressions the model refuses.
    #[test]
    fn the_filter_dialog_writes_expressions_the_model_accepts() {
        use tailhawk_core::filter::{Chip, Polarity};
        let cases = [
            (None, 0, "timeout", false, false, "timeout"),
            // Text that reads as an expression is quoted so it means its letters.
            (
                None,
                0,
                "level >= Warning",
                false,
                false,
                "\"level >= Warning\"",
            ),
            (None, 0, "Retry", false, true, "/Retry/"),
            (None, 0, "a|b", true, false, "/a|b/i"),
            (None, 0, "a|b", true, true, "/a|b/"),
            (
                Some("level"),
                6,
                "Warning",
                false,
                false,
                "level >= Warning",
            ),
            (Some("elapsed"), 5, "300", false, false, "elapsed > 300"),
            (
                Some("source"),
                8,
                "Api",
                false,
                false,
                "startsWith(source, \"Api\")",
            ),
            (
                Some("message"),
                0,
                "dispatch",
                false,
                false,
                "contains(message, \"dispatch\")",
            ),
            (
                Some("source"),
                7,
                "api",
                false,
                false,
                "source like \"api\"",
            ),
            // The owner's helper, 2026-10-28: one of, from a comma list; empty and not empty
            // with no value at all.
            (
                Some("reason"),
                10,
                "probe, payload , scanner,",
                false,
                false,
                "reason in [\"probe\", \"payload\", \"scanner\"]",
            ),
            (
                Some("status"),
                10,
                "403,444",
                false,
                false,
                "status in [403, 444]",
            ),
            (
                Some("name"),
                10,
                "\"Smith, John\", Jane",
                false,
                false,
                "name in [\"Smith, John\", \"Jane\"]",
            ),
            (Some("trace"), 11, "ignored", false, false, "trace = \"\""),
            (Some("trace"), 12, "", false, false, "trace != \"\""),
        ];
        for (column, op, value, regex, case, want) in cases {
            let got = compose_filter(column, op, value, regex, case);
            assert_eq!(got, want, "compose({column:?}, {op}, {value:?})");
            assert!(
                Chip::parse(&got, Polarity::Include).is_ok(),
                "{got:?} does not parse"
            );
        }
    }

    /// What the three column-only operators write when there is nothing to write: nothing, so
    /// the status line asks for a filter rather than showing one the grammar rejects.
    #[test]
    fn one_of_with_nothing_to_list_and_a_column_operator_over_any_column_write_nothing() {
        assert_eq!(compose_filter(Some("status"), 10, "", false, false), "");
        assert_eq!(compose_filter(Some("status"), 10, " , ,", false, false), "");
        assert_eq!(compose_filter(None, 10, "a, b", false, false), "");
        assert_eq!(compose_filter(None, 11, "", false, false), "");
    }

    /// Each template writes a pattern the grammar accepts as a whole-record regex, and the
    /// pattern matches the line it names and not its neighbour — the owner's "build regexes",
    /// 2026-10-28. The words typed are words: a path's backslash and a dot are quoted, not read.
    #[test]
    fn a_regex_template_writes_a_pattern_that_matches_what_it_names() {
        use tailhawk_core::filter::{Chip, Polarity, Truth};
        use tailhawk_core::record::Record;
        let cases: &[(usize, &str, &str, &str, &str)] = &[
            (
                1,
                "timeout, refused,",
                r"(\btimeout\b|\brefused\b)",
                "connection refused by peer",
                "the timeouts were raised",
            ),
            (
                1,
                "C:\\Temp, a.b",
                r"(\bC:\\Temp\b|\ba\.b\b)",
                "wrote C:\\Temp\\x.log",
                "wrote C:\\Temporary",
            ),
            // A word with no edge to bound takes no boundary, or it would match nothing.
            (
                1,
                "timeout, (retry)",
                r"(\btimeout\b|\(retry\))",
                "sending (retry) now",
                "sending retry now",
            ),
            (
                2,
                "GET /api",
                r"^GET /api",
                "GET /api/v1 200",
                "a GET /api/v1 200",
            ),
            (2, "[api]", r"^\[api\]", "[api] up", "x [api] up"),
            (
                3,
                "(retry)",
                r"\(retry\)$",
                "sending (retry)",
                "sending (retry) now",
            ),
            (
                4,
                "4xx, 503",
                r"(\b4\d\d\b|\b503\b)",
                "status 404 returned",
                "status 200 returned, 5030 bytes",
            ),
            (
                4,
                "40x, 4xx-5xx",
                r"(\b40\d\b|\b4\d\d\-5\d\d\b)",
                "code 404-503",
                "code 4045",
            ),
            (
                5,
                "ignored",
                r"\b(?:\d{1,3}\.){3}\d{1,3}\b",
                "from 10.0.42.7:443",
                "from host-10-0-42 port 443",
            ),
            (
                6,
                "",
                r"\b[0-9A-Fa-f]{8}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{4}-[0-9A-Fa-f]{12}\b",
                "trace 3F2504E0-4F89-11D3-9A0C-0305E82C3301 ok",
                "trace 3F2504E0-4F89-11D3 ok",
            ),
            (
                7,
                "",
                r"\d{4}-\d{2}-\d{2}[ T]\d{2}:\d{2}:\d{2}",
                "[2026-10-29 08:15:03.112] started",
                "started at 08:15",
            ),
        ];
        for (template, value, want, hit, miss) in cases {
            let got = composer_value(None, true, *template, value);
            assert_eq!(&got, want, "template {template} over {value:?}");
            let expression = compose_filter(None, 0, &got, true, true);
            let chip = Chip::parse(&expression, Polarity::Include)
                .unwrap_or_else(|e| panic!("{expression:?} does not parse: {e}"));
            let keeps = |line: &str| chip.predicate.eval(&Record::unparsed(line)) == Truth::True;
            assert!(keeps(hit), "{expression} misses {hit:?}");
            assert!(!keeps(miss), "{expression} takes {miss:?}");
        }
        // And under the grammar's `i` flag, which is the composer's default, a boundary still
        // bounds.
        let relaxed = compose_filter(
            None,
            0,
            &composer_value(None, true, 1, "timeout"),
            true,
            false,
        );
        assert_eq!(relaxed, r"/(\btimeout\b)/i");
        let chip = Chip::parse(&relaxed, Polarity::Include).expect("parses");
        assert_eq!(
            chip.predicate.eval(&Record::unparsed("The TIMEOUT fired")),
            Truth::True
        );
        assert_eq!(
            chip.predicate.eval(&Record::unparsed("The TIMEOUTS fired")),
            Truth::False
        );
    }

    /// *Quote text* quotes once: the quoted form of a value counts as quoted, so the button
    /// greys rather than quoting the quotes; a regex typed by hand is not quoted, and empty
    /// text has nothing to quote.
    #[test]
    fn quote_text_quotes_once() {
        use tailhawk_core::search::Pattern;
        assert!(!is_quoted("a.b"));
        assert!(is_quoted(&Pattern::escape("a.b")));
        assert!(is_quoted(&Pattern::escape("C:\\Temp\\x.log (1)")));
        assert!(!is_quoted(r"\d+"));
        assert!(is_quoted(""));
        assert!(is_quoted("plain words"));
        assert_eq!(
            composer_enabling(true, true, 0, 0, "a.b"),
            (true, true, true),
            "a whole-record regex with words to quote"
        );
        assert_eq!(
            composer_enabling(true, true, 0, 0, r"a\.b"),
            (true, true, false),
            "already quoted"
        );
        assert_eq!(
            composer_enabling(true, true, 0, 5, "x"),
            (false, true, false),
            "a shape template reads no value"
        );
        assert_eq!(
            composer_enabling(true, true, 0, 1, "x"),
            (true, true, false),
            "a word template quotes its own words"
        );
        assert_eq!(
            composer_enabling(true, false, 0, 1, "x"),
            (true, false, false),
            "no regex, no template"
        );
        assert_eq!(
            composer_enabling(false, true, 11, 1, "x"),
            (false, false, false),
            "a column, and an operator that takes no value"
        );
    }

    /// Where no regex runs — a column, or the box unticked — or no template is chosen, the value
    /// is what was typed; and a template with no words to write from writes nothing, so the
    /// status line asks for a filter rather than showing `\b()\b`.
    #[test]
    fn a_template_applies_only_to_a_whole_record_regex_and_needs_words_to_write_from() {
        assert_eq!(composer_value(Some("status"), true, 1, "a, b"), "a, b");
        assert_eq!(composer_value(None, false, 1, "a, b"), "a, b");
        assert_eq!(composer_value(None, true, 0, "a|b"), "a|b");
        for template in [1, 4] {
            assert_eq!(
                composer_value(None, true, template, " , "),
                "",
                "{template}"
            );
        }
        for template in [2, 3] {
            assert_eq!(
                composer_value(None, true, template, "   "),
                "",
                "{template}"
            );
        }
        assert!(!template_takes_no_value(4));
        assert!(template_takes_no_value(5));
        assert_eq!(REGEX_TEMPLATES.len(), 8);
        assert_eq!(REGEX_TEMPLATES[1], "any of these words");
        assert_eq!(REGEX_TEMPLATES[4], "a status like 4xx or 503");
        assert_eq!(REGEX_TEMPLATES[5], "an IPv4 address");
        assert_eq!(compose_filter(None, 12, "", false, false), "");
        assert_eq!(
            compose_filter(None, 0, "a, b", false, false),
            "\"a, b\"",
            "the whole-record operators still write the phrase, quoted as a phrase is"
        );
        assert!(!op_takes_no_value(10));
        assert!(op_takes_no_value(11));
        assert!(op_takes_no_value(12));
        assert_eq!(FILTER_OPS.len(), 13);
        assert_eq!(FILTER_OPS_ANY, 10);
        assert_eq!(
            split_list("\"a, b\", c,, d "),
            ["a, b", "c", "d"],
            "commas inside quotes are the value's own"
        );
    }

    /// **The scope list shows the readable name and the expression says the file's own.**
    ///
    /// The owner asked for the friendly names on 2026-09-22. The mistake that asks for is reading
    /// `label` where `name` belongs: it **compiles**, and it builds a filter against a field no
    /// file has, so the view empties with nothing on screen to say why. The dialog's own path
    /// reads live controls and cannot be tested, which is why the choice was lifted into
    /// [`scope_name`] — and why this asserts on it rather than on a string the dialog produced.
    #[test]
    fn the_expression_is_scoped_by_the_field_name_not_the_heading() {
        use tailhawk_core::filter::{Chip, Polarity};
        let columns = vec![
            FilterColumn {
                label: "Timestamp".to_owned(),
                name: "@t".to_owned(),
            },
            FilterColumn {
                label: "app".to_owned(),
                name: "app".to_owned(),
            },
        ];
        // Item 0 is "any column", so a real selection starts at 1.
        assert_eq!(scope_name(&columns, 0), None, "any column scopes nothing");
        assert_eq!(scope_name(&columns, -1), None, "nothing selected");
        assert_eq!(
            scope_name(&columns, 1),
            Some("@t"),
            "the CLEF field, not the Timestamp the reader picked"
        );
        assert_eq!(scope_name(&columns, 2), Some("app"));
        assert_eq!(
            scope_name(&columns, 99),
            None,
            "past the end is not a panic"
        );

        // And what it hands over composes into a filter the model can actually parse.
        let expression = compose_filter(scope_name(&columns, 1), 0, "2026", false, false);
        assert!(
            Chip::parse(&expression, Polarity::Include).is_ok(),
            "{expression:?} does not parse"
        );
        assert!(
            expression.contains("@t") && !expression.contains("Timestamp"),
            "the field is the file's own spelling: {expression:?}"
        );
    }

    /// The dialog data: current selections found, and a face in use but not installed still shown.
    #[test]
    fn the_prefs_choice_keeps_an_uninstalled_face_visible() {
        let choice = PrefsChoice::of(
            "dark",
            "Consolas",
            16,
            vec!["Cascadia Mono".into(), "Consolas".into()],
        );
        assert_eq!(choice.themes[choice.theme], "dark");
        assert_eq!(choice.faces[choice.face], "Consolas");
        assert_eq!(choice.size, 16);
        assert!(!choice.accepted);

        let missing = PrefsChoice::of("system", "Fantasque", 12, vec!["Consolas".into()]);
        assert_eq!(
            missing.faces[missing.face], "Fantasque",
            "the face in use is shown even when this machine does not have it"
        );
        assert_eq!(missing.faces.len(), 2);
    }

    fn spec(name: &str, fg: Option<[f32; 4]>, bg: Option<[f32; 4]>) -> tailhawk_core::rules::Spec {
        tailhawk_core::rules::Spec {
            name: name.to_owned(),
            pattern: name.to_owned(),
            where_: None,
            fg,
            bg,
            whole_line: false,
            enabled: true,
            case_insensitive: false,
            literal: false,
        }
    }

    const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
    const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

    /// **The swatch beside the pick button is painted, or it is left alone.**
    ///
    /// The owner's objection, 2026-10-02: *"after selecting a colur, that colour should be showing,
    /// not its rgb value"* — the fields held `#d75f5f` while the list column beside them had been
    /// showing a sample since 2026-08-27, so the dialog disagreed with itself about its own point.
    ///
    /// **An unset colour must show nothing.** A rule may set only a background, and a swatch filled
    /// with some default would claim a choice nobody made.
    #[test]
    fn a_swatch_is_painted_only_when_the_rule_names_a_colour() {
        // Byte order is `0x00BBGGRR` for a `COLORREF`, which is the reverse of how it is written.
        assert_eq!(swatch_colour("#d75f5f"), Some(0x005F_5FD7));
        assert_eq!(swatch_colour("#000000"), Some(0x0000_0000));
        assert_eq!(swatch_colour("#ffffff"), Some(0x00FF_FFFF));

        // `rules::colour` accepts the `#rgb` shorthand as well, which this assumed it did not —
        // the test caught that, and the shorthand is what a hand-written rules file may hold.
        assert_eq!(swatch_colour("#fff"), Some(0x00FF_FFFF));
        assert_eq!(swatch_colour("#f00"), Some(0x0000_00FF), "red, in BGR");

        for nothing in ["", "   ", "not a colour", "d75f5f", "#gggggg", "#ffff"] {
            assert_eq!(
                swatch_colour(nothing),
                None,
                "{nothing:?} is not a colour and must leave the box unpainted"
            );
        }
    }

    /// **The Colour column shows a colour, not a description of one.**
    ///
    /// The owner's objection, 2026-08-27: the column read `#d75f5f on #1c1c1c`, and nobody reads
    /// hex and pictures a shade. What the cell holds now is a fixed word on every coloured row, so
    /// the eye compares colours rather than parsing numbers.
    #[test]
    fn the_colour_column_holds_a_sample_rather_than_a_hex_pair() {
        let editor = tailhawk_core::ruleset::Editor::new(
            "t",
            vec![
                spec("both", Some(RED), Some(BLUE)),
                spec("fg only", Some(RED), None),
                spec("bg only", None, Some(BLUE)),
                spec("neither", None, None),
            ],
        );
        let cells = rules_row_cells(&editor);
        let colour: Vec<&str> = cells.iter().map(|c| c[3].as_str()).collect();
        assert_eq!(colour, [SWATCH_TEXT, SWATCH_TEXT, SWATCH_TEXT, ""]);
        for cell in &colour {
            assert!(!cell.contains('#'), "a hex value survived in {cell:?}");
        }
    }

    /// **An unset colour stays unset**, rather than being guessed into a default.
    ///
    /// A rule with only a foreground must keep the list's own background: painting a white behind
    /// it would show the user a colour they never chose, and the rules file treats an absent colour
    /// as absent rather than as a default. `None` inside the pair is what carries that.
    #[test]
    fn a_swatch_paints_only_the_halves_the_rule_actually_set() {
        let editor = tailhawk_core::ruleset::Editor::new(
            "t",
            vec![
                spec("both", Some(RED), Some(BLUE)),
                spec("fg only", Some(RED), None),
                spec("bg only", None, Some(BLUE)),
                spec("neither", None, None),
            ],
        );
        let swatches = rules_row_swatches(&editor);
        // COLORREF is 0x00bbggrr, so pure red is 0x0000FF and pure blue is 0xFF0000.
        assert_eq!(swatches[0], Some((Some(0x0000_00FF), Some(0x00FF_0000))));
        assert_eq!(swatches[1], Some((Some(0x0000_00FF), None)));
        assert_eq!(swatches[2], Some((None, Some(0x00FF_0000))));
        assert_eq!(swatches[3], None, "a rule with no colours shows nothing");
    }

    /// The swatches line up with the cells one for one, because custom draw indexes them by the
    /// list row it is painting. A pair that could ever be a different length than the other is a
    /// swatch drawn on the wrong rule.
    #[test]
    fn every_row_has_exactly_one_swatch_answer() {
        let editor = tailhawk_core::ruleset::Editor::new(
            "t",
            vec![
                spec("a", Some(RED), None),
                spec("b", None, None),
                spec("c", None, Some(BLUE)),
            ],
        );
        assert_eq!(
            rules_row_swatches(&editor).len(),
            rules_row_cells(&editor).len()
        );
    }

    /// **The whole custom-draw conversation, with no window in it.**
    ///
    /// Every stage has to answer correctly or the cell never arrives: a control told nothing at
    /// `CDDS_PREPAINT` never asks about items, and one told nothing at `CDDS_ITEMPREPAINT` never
    /// asks about subitems. Each of those silences looks exactly like "the feature does nothing".
    #[test]
    fn each_stage_asks_the_control_for_the_next_one_down() {
        let rows = [Some((Some(0x0000_00FF), None))];
        assert_eq!(
            rules_swatch_for(CDDS_PREPAINT, 0, 0, &rows),
            Swatch::Items,
            "the control must be asked about items"
        );
        assert_eq!(
            rules_swatch_for(CDDS_ITEMPREPAINT, 0, 0, &rows),
            Swatch::Subitems,
            "and then about subitems"
        );
        assert_eq!(
            rules_swatch_for(
                CDDS_ITEMPREPAINT | CDDS_SUBITEM,
                RULES_COLOUR_COLUMN,
                0,
                &rows
            ),
            Swatch::Tint(Some(0x0000_00FF), None)
        );
    }

    /// Only the Colour column is claimed, and a row with nothing to show is left alone — including
    /// a row index past the end, which is what a repaint arriving between a delete and a refill
    /// looks like.
    #[test]
    fn every_other_cell_is_left_to_the_control() {
        let rows = [Some((Some(0x0000_00FF), Some(0x00FF_0000))), None];
        let subitem = |n| rules_swatch_for(CDDS_ITEMPREPAINT | CDDS_SUBITEM, n, 0, &rows);
        for column in [0, 1, 2, 4] {
            assert_eq!(subitem(column), Swatch::Leave, "column {column}");
        }
        let cell = |at| {
            rules_swatch_for(
                CDDS_ITEMPREPAINT | CDDS_SUBITEM,
                RULES_COLOUR_COLUMN,
                at,
                &rows,
            )
        };
        assert_eq!(cell(1), Swatch::Leave, "a rule with no colours");
        assert_eq!(cell(9), Swatch::Leave, "a row that is not there");
        assert_eq!(
            rules_swatch_for(
                windows::Win32::UI::Controls::CDDS_POSTPAINT.0,
                RULES_COLOUR_COLUMN,
                0,
                &rows
            ),
            Swatch::Leave,
            "a stage we did not ask for"
        );
    }

    /// **The selected row's swatch has to survive the selection.** `LVS_EX_FULLROWSELECT` paints
    /// every cell of the selected row in the system highlight, over the colours custom draw just
    /// supplied — which is why the owner reported seeing no swatches at all while the unselected
    /// row below was painting correctly. Measured on 2026-09-01: 8,497 pixels of selection blue in
    /// the list, the foreground colour `#ff7a6b` nowhere in it, and the background `#3b2e0f` of the
    /// unselected row present 3,306 times.
    #[test]
    fn a_tinted_cell_is_not_drawn_as_selected() {
        use windows::Win32::UI::Controls as c;
        let selected = c::CDIS_SELECTED.0 | c::CDIS_FOCUS.0;
        assert_eq!(
            tinted_state(selected),
            0,
            "the swatch must not be painted over by the highlight"
        );
        assert_eq!(
            tinted_state(selected | c::CDIS_HOT.0),
            c::CDIS_HOT.0,
            "every other state is the control's business and is left alone"
        );
        assert_eq!(tinted_state(0), 0);
    }

    /// **The codes are the control's, not ours.** `CDRF_NOTIFYITEMDRAW` and
    /// `CDRF_NOTIFYSUBITEMDRAW` are the same bit read two ways, and answering the wrong one — or a
    /// stage constant off by a bit — produces a feature that compiles, runs and paints nothing.
    /// This is the WinHTTP constant all over again, so the values are checked rather than trusted.
    #[test]
    fn the_hand_declared_custom_draw_constants_match_the_official_bindings() {
        use windows::Win32::UI::Controls as c;
        assert_eq!(CDDS_PREPAINT, c::CDDS_PREPAINT.0);
        assert_eq!(CDDS_ITEMPREPAINT, c::CDDS_ITEMPREPAINT.0);
        assert_eq!(CDDS_SUBITEM, c::CDDS_SUBITEM.0);
        assert_eq!(CDRF_DODEFAULT, c::CDRF_DODEFAULT as isize);
        assert_eq!(CDRF_NEWFONT, c::CDRF_NEWFONT as isize);
        assert_eq!(CDRF_NOTIFYITEMDRAW, c::CDRF_NOTIFYITEMDRAW as isize);
        assert_eq!(CDRF_NOTIFYSUBITEMDRAW, c::CDRF_NOTIFYSUBITEMDRAW as isize);
        assert_eq!(CDIS_SELECTED, c::CDIS_SELECTED.0);
        assert_eq!(CDIS_FOCUS, c::CDIS_FOCUS.0);
        assert_eq!(NM_CUSTOMDRAW, c::NM_CUSTOMDRAW);
        assert_eq!(RULES_COLOUR_COLUMN, 3, "the Colour column's position");
    }
}
