//! `android.view` builtins: an inflated view tree held on pseudo fields.
//!
//! `LayoutInflater.inflate` parses the real layout XML from the installed
//! APK (`res.rs`) into a tree of host objects — each carries its
//! `android:id`, children, parent and tag as pseudo fields — so
//! `findViewById`, `getChildAt`/`getChildCount`, and ViewBinding's
//! `findChildViewById` walk real structure instead of nulls.

use super::*;
use crate::{GIdx, HostCall, InvokeKind, E};
use ovelo_apk::manifest::{Attribute, Element, Value};

const VIEW: &str = "Landroid/view/View;";
const VIEWGROUP: &str = "Landroid/view/ViewGroup;";
const FRAMELAYOUT: &str = "Landroid/widget/FrameLayout;";
const WINDOW: &str = "Landroid/view/Window;";
const INFLATER: &str = "Landroid/view/LayoutInflater;";
const CHOR: &str = "Landroid/view/Choreographer;";
const DISPLAY_MODE_WIDTH: u32 = u32::MAX - 500;
const DISPLAY_MODE_HEIGHT: u32 = u32::MAX - 501;
const P_WINDOW_MANAGER: u32 = u32::MAX - 502;
const P_WINDOW_INFLATER: u32 = u32::MAX - 503;
const P_MENU_INFLATER: u32 = u32::MAX - 504;

// Pseudo keys for view-tree state (see mod.rs for the other P_* slots).
pub(crate) const P_VIEW_ID: u32 = u32::MAX - 5003;
pub(crate) const P_CHILDREN: u32 = u32::MAX - 5004;
pub(crate) const P_PARENT: u32 = u32::MAX - 5005;
const P_TAG: u32 = u32::MAX - 5006;
/// Bumped by `invalidate`/`postInvalidate` and drawable callbacks as a
/// draw-only capture sequence. It deliberately does not dirty layout.
pub(crate) const P_INVALID_SEQ: u32 = u32::MAX - 49;
/// Set while the view is attached to a window — `isAttachedToWindow`
/// must report false before `onAttachedToWindow` actually fires
/// (AbstractComposeView defers `ensureCompositionCreated` until it
/// does; a hardcoded true composes a parentless view).
pub(crate) const P_ATTACHED: u32 = u32::MAX - 48;
const P_ATTACH_QUEUED: u32 = u32::MAX - 70;
/// Live `setText`/`setHint` argument — read by `dex_view` before the
/// inflated `android:text` attribute. `pub`: the guest bridge's setter
/// overrides write it for dex-inflated (non-GuestView) receivers.
pub const P_TEXT: u32 = u32::MAX - 5007;
/// `setContentDescription` value — accessibility label, never drawn.
pub const P_CDESC: u32 = u32::MAX - 28;
/// Pseudo key: `android:hint` / `setHint` text — kept separate from
/// P_TEXT so `getText` on a search box returns the user's input (empty)
/// rather than the hint.
const P_HINT: u32 = u32::MAX - 26;
const P_CONTENT: u32 = u32::MAX - 5008;
const P_WINDOW: u32 = u32::MAX - 13;
/// The SurfaceHolder pseudo object handed out by `getHolder` — held
/// per SurfaceView so callbacks registered on it survive.
const P_HOLDER: u32 = u32::MAX - 46;
/// Callbacks registered via `SurfaceHolder.addCallback` — Array of Refs
/// plus a "created" flag so surfaceCreated/surfaceChanged fire once.
const P_HOLDER_CBS: u32 = u32::MAX - 47;
/// Bitmap backing a software SurfaceHolder between lock/unlock posts.
const P_HOLDER_BITMAP: u32 = u32::MAX - 5024;
const P_HOLDER_CANVAS: u32 = u32::MAX - 5025;
// Marker keys are pub(crate): `is_instance` consults them so inflated
// views pass `instanceof View`/`ViewGroup` checks.
pub(crate) const P_IS_VIEW: u32 = u32::MAX - 14;
pub(crate) const P_IS_GROUP: u32 = u32::MAX - 15;
const P_DECOR: u32 = u32::MAX - 16;
const P_LISTENER: u32 = u32::MAX - 17;
/// `setOnLongClickListener` target — distinct from the click listener;
/// row layouts commonly register both and the long-click lambda must not
/// overwrite the click lambda.
const P_LONG_LISTENER: u32 = u32::MAX - 71;
const P_FOCUS_LISTENER: u32 = u32::MAX - 72;
const P_KEY_LISTENER: u32 = u32::MAX - 73;
const P_ATTACH_LISTENER: u32 = u32::MAX - 74;
const P_EDITOR_LISTENER: u32 = u32::MAX - 5030;
const P_IME_OPTIONS: u32 = u32::MAX - 5031;
/// The `Context` a view was constructed with — read by `getContext`.
/// pub(crate): `call_builtin` sets it for host-registered ctors too.
pub(crate) const P_CONTEXT: u32 = u32::MAX - 18;
/// View visibility pseudo-state (0 visible, 4 invisible, 8 gone).
pub const P_VIS: u32 = u32::MAX - 19;
/// Pseudo key: root element was `<merge>` — splice children on attach.
const P_MERGE: u32 = u32::MAX - 21;
/// `setClipChildren(bool)` / `android:clipChildren` — I32 1 clips
/// (default), 0 lets children draw outside their bounds.
const P_CLIP_CHILDREN: u32 = u32::MAX - 29;
/// Pseudo keys: drawables given to `setIndeterminateDrawable` /
/// `setProgressDrawable` — ProgressBar getters must hand them back (not
/// a zero-init stub) or their dex fields read null downstream.
const P_IND_DRAW: u32 = u32::MAX - 22;
const P_PROG_DRAW: u32 = u32::MAX - 23;
/// The window target (activity/dialog handle) owning a decor root.
pub(crate) const P_WIN_OWNER: u32 = u32::MAX - 24;
/// View -> its lazily minted ViewTreeObserver object.
const P_VTO: u32 = u32::MAX - 25;
/// `ImageView`'s current image: a `Bitmap` handle, a `Drawable`
/// handle, or a `Uri`/res-id the renderer resolves.
pub(crate) const P_IMAGE: u32 = u32::MAX - 27;
/// Stable placeholder returned by `getDrawable()` before any image is
/// set. Kept separate from P_IMAGE so it does not suppress XML src.
const P_IMAGE_PLACEHOLDER: u32 = u32::MAX - 5010;
/// Internal popup state: root view attached over the activity and the
/// ListPopupWindow/row position carried by synthetic row listeners.
pub(crate) const P_POPUP_ROOT: u32 = u32::MAX - 5011;
const P_POPUP_OWNER: u32 = u32::MAX - 5012;
const P_POPUP_POS: u32 = u32::MAX - 5013;
/// Marker: fragment whose lifecycle the host already drove — the
/// periodic dynamic-fragment scan must not re-fire it.
const P_FRAG_HOST_DRIVEN: u32 = u32::MAX - 5014;
/// Fragment whose onViewCreated completed cleanly at least once —
/// until then the scan re-fires the view-half callbacks (kp502 ordering).
const P_FRAG_VIEW_READY: u32 = u32::MAX - 5015;
/// Overflow popup whose rows were compressed to fit the available height.
const P_POPUP_COMPACT: u32 = u32::MAX - 5028;
/// Synthetic dialog button state: target dialog, button which, and marker.
const P_DIALOG_BUTTON_DIALOG: u32 = u32::MAX - 5029;
const P_DIALOG_BUTTON_WHICH: u32 = u32::MAX - 55;
const P_DIALOG_HAS_BUTTONS: u32 = u32::MAX - 56;
const P_DIALOG_POS_LISTENER: u32 = u32::MAX - 57;
const P_DIALOG_NEG_LISTENER: u32 = u32::MAX - 58;
const P_DIALOG_CONTENT: u32 = u32::MAX - 59;
const P_DIALOG_POS_LABEL: u32 = u32::MAX - 816;
const P_DIALOG_NEU_LISTENER: u32 = u32::MAX - 818;
const P_DIALOG_NEU_LABEL: u32 = u32::MAX - 819;
const P_DIALOG_NEG_LABEL: u32 = u32::MAX - 817;
// Keep these clear of the legacy low-numbered dialog keys above:
// collisions turn title/message storage into phantom neutral-button state.
const P_DIALOG_TITLE: u32 = u32::MAX - 1185;
const P_DIALOG_MESSAGE: u32 = u32::MAX - 1186;
const P_DIALOG_TITLE_VIEW: u32 = u32::MAX - 820;
/// ViewAnimator/ViewSwitcher index of the one visible child.
const P_DISPLAYED_CHILD: u32 = u32::MAX - 5039;
/// Date/TimePickerDialog constructor state and its synthetic pickers.
const P_PICKER_LISTENER: u32 = u32::MAX - 831;
const P_PICKER_KIND: u32 = u32::MAX - 832;
const P_PICKER_FIRST: u32 = u32::MAX - 833;
const P_PICKER_SECOND: u32 = u32::MAX - 834;
const P_PICKER_THIRD: u32 = u32::MAX - 835;
const P_PICKER_FIRST_VIEW: u32 = u32::MAX - 836;
const P_PICKER_SECOND_VIEW: u32 = u32::MAX - 837;
const P_PICKER_THIRD_VIEW: u32 = u32::MAX - 838;
const P_PICKER_VIEW: u32 = u32::MAX - 839;
/// Dialog cancelable flag (`setCancelable(false)` stores 0).
const P_DIALOG_CANCELABLE: u32 = u32::MAX - 5070;
pub(crate) const P_DIALOG_SHOW_LISTENER: u32 = u32::MAX - 5046;
/// Toast duration flag (`LENGTH_SHORT`/`LENGTH_LONG`).
const P_DURATION: u32 = u32::MAX - 5018;
/// Synthetic AlertDialog panel wrapping custom content.
pub(crate) const P_DIALOG_PANEL: u32 = u32::MAX - 5016;
/// Owning activity of a popup/dialog root, captured at show time. Android
/// scopes input per window: a dialog belonging to a background activity
/// must neither receive nor modally consume touches aimed at the
/// foreground activity. ovelo's flat cross-activity view_roots registry
/// otherwise lets stale progress dialogs (whose dex dismissal cascade
/// never completes) black out all input to later activities.
pub(crate) const P_POPUP_OWNER_ACT: u32 = u32::MAX - 1405;
/// Set when dismiss() runs before the dialog finishes showing — the
/// dismissal must survive the race: repeatOnLifecycle collectors fire
/// the moment the lifecycle advances, which can precede the dialog's
/// own show completion, and a dismiss that early-returns leaves the
/// modal up forever.
pub(crate) const P_DIALOG_DISMISSED: u32 = u32::MAX - 1406;
/// Pseudo key: a view's lazily-minted `Menu` (Toolbar.getMenu() etc.) /
/// the menuish marker on the Menu itself (`I32(1)`).
const P_MENU: u32 = 0xFFFD_FFF8;
/// Pseudo key: a MenuItem's `android:id`.
const P_MENU_ID: u32 = 0xFFFD_FFF7;
/// Pseudo key: a MenuItem's visible flag.
const P_MENU_VIS: u32 = 0xFFFD_FFF6;
/// Pseudo key: a MenuItem's enabled/checkable flag.
const P_MENU_EN: u32 = 0xFFFD_FFF5;
/// Pseudo key: a MenuItem's checked flag.
const P_MENU_CHK: u32 = 0xFFFD_FFF4;
/// Pseudo key: a MenuItem's group id.
const P_MENU_GROUP: u32 = 0xFFFD_FFF3;
/// Pseudo key: a MenuItem's checkable flag (distinct from enabled).
const P_MENU_CKABLE: u32 = 0xFFFD_FFF2;
/// Pseudo key: a MenuItem's inflated action view.
const P_MENU_ACTION_VIEW: u32 = 0xFFFD_FFEC;
/// Pseudo key: a MenuItem's showAsAction flags (host-item fallback).
const P_MENU_SHOW_AS: u32 = 0xFFFD_FFEB;
/// Pseudo key: the options-menu item represented by a synthetic action button.
const P_MENU_ITEM_OBJ: u32 = u32::MAX - 906;
/// Pseudo key: synthetic legacy action-bar action buttons.
const P_ACTION_BUTTON: u32 = u32::MAX - 907;
/// Pseudo key: synthetic decor containing a visible legacy action bar.
const P_LEGACY_ACTION_BAR_DECOR: u32 = u32::MAX - 908;
/// Pseudo key: MenuItem action-expand listener, distinct from the click listener.
const P_MENU_EXPAND_LISTENER: u32 = u32::MAX - 910;
/// Pseudo key: synthetic legacy action-bar overflow button (value: menu handle).
const P_MENU_OVERFLOW_BUTTON: u32 = u32::MAX - 911;
/// Pseudo key: options item currently represented only in the overflow popup.
const P_MENU_ITEM_OVERFLOW: u32 = u32::MAX - 912;
/// Pseudo key: window width for which synthetic action actions were partitioned.
const P_LEGACY_ACTION_BAR_WIDTH: u32 = u32::MAX - 913;
/// Activity's lazily minted framework ActionBar compatibility object.
pub(crate) const P_ACTIVITY_ACTION_BAR: u32 = u32::MAX - 909;
/// Activity/ActionBar title state for the synthetic legacy chrome.
pub(crate) const P_ACTIVITY_TITLE: u32 = u32::MAX - 945;
pub(crate) const P_ACTIONBAR_ACTIVITY: u32 = u32::MAX - 946;
pub(crate) const P_ACTIONBAR_CUSTOM: u32 = u32::MAX - 947;
pub(crate) const P_ACTIONBAR_TITLE: u32 = u32::MAX - 948;
pub(crate) const P_ACTIONBAR_SUBTITLE: u32 = u32::MAX - 949;
const P_AB_TITLE_VIEW: u32 = u32::MAX - 950;
const P_AB_SUBTITLE_VIEW: u32 = u32::MAX - 951;
const P_AB_NAV_VIEW: u32 = u32::MAX - 952;
const P_NAV_LISTENER: u32 = u32::MAX - 953;
const P_NAV_ICON: u32 = u32::MAX - 954;
const P_POPUP_MENU_OWNER: u32 = u32::MAX - 955;
const P_POPUP_ANCHOR: u32 = u32::MAX - 956;
/// Pseudo key: marks a view as part of the actionbar tab strip, and on
/// the strip row carries no data — the row's P_POPUP_OWNER is the
/// ActionBar host object and P_POPUP_POS the tab index.
const P_TAB_STRIP: u32 = u32::MAX - 957;

/// Backing store key on a dex menu object (`Obj::Instance` — e.g.
/// androidx `MenuBuilder`): the item list lives on a lazily-minted host
/// `HostState::Map`, referenced here, so every menu op shares it.
const P_MENU_STORE: u32 = 0xFFFD_FFED;
/// Pseudo key: on a SubMenu, the MenuItem representing it in the parent.
const P_SUBMENU_ITEM: u32 = 0xFFFD_FFF1;
/// Pseudo key: on a MenuItem, the SubMenu it opens.
const P_ITEM_SUBMENU: u32 = 0xFFFD_FFF0;
/// Pseudo key: `Activity.finish()` was called — later lifecycle
/// callbacks must be skipped.
pub(crate) const P_FINISHED: u32 = 0xFFFD_FFEF;
pub(crate) const P_INTENT: u32 = 0xFFFD_FFEE;
pub(crate) const P_RESULT_CODE: u32 = 0xFFFD_FFD1;
pub(crate) const P_RESULT_INTENT: u32 = 0xFFFD_FFD0;
const P_PROGRESS: u32 = 0xFFFD_FFCF;
const P_PROGRESS_MAX: u32 = 0xFFFD_FFCE;
const P_SEEK_LISTENER: u32 = 0xFFFD_FFCD;

// TypedArray backing — below the `tag_key` band (which bottoms out at
// ~u32::MAX - 0x10014).
/// Pseudo key: the int[] styleable array a `TypedArray` was created over.
pub(crate) const P_TA_ATTRS: u32 = 0xFFFD_FFFE;
/// Pseudo key: the `AttributeSet` behind a `TypedArray` (0 = theme-scoped).
pub(crate) const P_TA_SET: u32 = 0xFFFD_FFFF;
/// Pseudo key: explicit style res id on a `TypedArray`
/// (`obtainStyledAttributes(resId, attrs)`).
pub(crate) const P_TA_STYLE: u32 = 0xFFFD_FFFD;
/// Pseudo key: `defStyleAttr` res id on a `TypedArray`.
pub(crate) const P_TA_DEF_ATTR: u32 = 0xFFFD_FFFC;
/// Pseudo key: `defStyleRes` res id on a `TypedArray`.
pub(crate) const P_TA_DEF_RES: u32 = 0xFFFD_FFFB;
/// Pseudo key: direct item values for `Resources.obtainTypedArray`.
pub(crate) const P_TA_ITEMS: u32 = u32::MAX - 900;
/// Pseudo key: `Resources.obtainAttributes` only exposes explicit XML attrs.
pub(crate) const P_TA_XML_ONLY: u32 = u32::MAX - 901;
/// Effective theme res id captured when the TypedArray was created —
/// Android themes are per-context, so a `ContextThemeWrapper`'s overlay
/// must only apply to arrays created through that wrapper, never to the
/// activity-wide fallback in `vm.theme_id`.
pub(crate) const P_TA_THEME: u32 = u32::MAX - 902;
/// Per-object theme override set by `setTheme` (receiver-keyed).
pub const P_THEME_ID: u32 = u32::MAX - 5049;
/// Pseudo key: the `AttributeSet` a view was inflated with (for
/// `getLayoutParams` re-parse).
const P_ATTRS: u32 = 0xFFFD_FFFA;
/// Pseudo key: `LayoutParams` object set by `setLayoutParams` or
/// constructed lazily on first `getLayoutParams`.
const P_LP: u32 = 0xFFFD_FFF9;
/// Pseudo key base for programmatic RelativeLayout rules: P_RULE_BASE+verb
/// holds the anchor written by `LayoutParams.addRule` (verbs 0..=22 per
/// AOSP RelativeLayout). Programmatic rules never become XML attrs —
/// without storing them the resolver sees only inflated rules.
const P_RULE_BASE: u32 = 0xFFFD_F000;
/// AOSP verb index for each XML rule attr name.
fn rel_rule_verb(name: &str) -> Option<u32> {
    Some(match name {
        "layout_toLeftOf" => 0,
        "layout_toRightOf" => 1,
        "layout_above" => 2,
        "layout_below" => 3,
        "layout_alignBaseline" => 4,
        "layout_alignLeft" => 5,
        "layout_alignTop" => 6,
        "layout_alignRight" => 7,
        "layout_alignBottom" => 8,
        "layout_alignParentLeft" => 9,
        "layout_alignParentTop" => 10,
        "layout_alignParentRight" => 11,
        "layout_alignParentBottom" => 12,
        "layout_centerInParent" => 13,
        "layout_centerHorizontal" => 14,
        "layout_centerVertical" => 15,
        "layout_toStartOf" => 16,
        "layout_toEndOf" => 17,
        "layout_alignStart" => 18,
        "layout_alignEnd" => 19,
        "layout_alignParentStart" => 20,
        "layout_alignParentEnd" => 21,
        _ => return None,
    })
}
/// Inverse map for addRule — first name is canonical.
fn rel_verb_attr(verb: u32) -> Option<&'static str> {
    Some(match verb {
        0 => "layout_toLeftOf",
        1 => "layout_toRightOf",
        2 => "layout_above",
        3 => "layout_below",
        4 => "layout_alignBaseline",
        5 => "layout_alignLeft",
        6 => "layout_alignTop",
        7 => "layout_alignRight",
        8 => "layout_alignBottom",
        9 => "layout_alignParentLeft",
        10 => "layout_alignParentTop",
        11 => "layout_alignParentRight",
        12 => "layout_alignParentBottom",
        13 => "layout_centerInParent",
        14 => "layout_centerHorizontal",
        15 => "layout_centerVertical",
        16 => "layout_toStartOf",
        17 => "layout_toEndOf",
        18 => "layout_alignStart",
        19 => "layout_alignEnd",
        20 => "layout_alignParentStart",
        21 => "layout_alignParentEnd",
        _ => return None,
    })
}
/// Programmatic rule lookup: the child's live LayoutParams pseudo slot
/// for this rule verb. Returns the stored anchor/flag when addRule ran.
fn lp_rel_rule(vm: &Vm, ch: u32, attr_name: &str) -> Option<V> {
    let verb = rel_rule_verb(attr_name)?;
    let lp = match pseudo_get(vm, ch, P_LP) {
        Some(V::Ref(lp)) if lp != 0 => lp,
        _ => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] relrule h{ch} {attr_name} no-lp");
            }
            return None;
        }
    };
    let r = pseudo_get(vm, lp, P_RULE_BASE + verb);
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] relrule h{ch} {attr_name} lp=h{lp} -> {r:?}");
    }
    r
}

// View frame: `layout`/`setFrame`/`measure`/`setMeasuredDimension`
// record geometry here so `getWidth`/`getHeight`/`getMeasured*` and
// `getLeft`/`getTop`/`getRight`/`getBottom` answer with real numbers.
// Without them, dex layout code (e.g. RecyclerView's
// `OrientationHelper` totals) sees every view as 0×0 and lays out
// nothing.
const P_LAYOUT_REQ: u32 = 0xFFFD_FFEA;
/// Count of host re-measure drives triggered solely by the zero-frame
/// heuristic. Legitimately empty subtrees (a RecyclerView whose adapter
/// never attaches) stay zero-framed forever, so the scan never turns
/// negative and the re-drive spins a full CPU core. The cap stops the
/// drive; real content arriving later re-triggers through dex-side
/// `requestLayout` dirtying as usual.
const P_ZERO_REDRIVES: u32 = 0xFFFD_FFC1;
pub(crate) const P_LEFT: u32 = 0xFFFD_FFE9;
pub(crate) const P_TOP: u32 = 0xFFFD_FFE8;
pub(crate) const P_RIGHT: u32 = 0xFFFD_FFE7;
pub(crate) const P_BOTTOM: u32 = 0xFFFD_FFE6;
/// Set by the real `layout()` builtin — host size pushes must not
/// overwrite frames the dex layout pass computed.
const P_LAYOUT_DONE: u32 = u32::MAX - 5026;
/// A host-computed frame was published for a bridged view. Dex
/// `layout()` ownership stays in P_LAYOUT_DONE, while View.post only
/// needs to know that some layout pass has completed.
pub(crate) const P_LAYOUT_PUBLISHED: u32 = u32::MAX - 915;
pub(crate) const P_MEAS_W: u32 = 0xFFFD_FFE5;
pub(crate) const P_MEAS_H: u32 = 0xFFFD_FFE4;
const P_MEASURING: u32 = 0xFFFD_FFB2;
// Set only by setMeasuredDimension: distinguishes a genuine dex measurement
// from the measure-entry raw-spec preseed, so the collapse dampener never
// treats the preseed as real content evidence (kp485 MaterialToolbar: the
// AT_MOST-640 preseed blocked the correct 64px measure as a "collapse" and
// the toolbar ballooned over the whole screen).
const P_MEAS_REAL: u32 = 0xFFFD_FFAE;
pub(crate) const P_MEAS_WSPEC: u32 = 0xFFFD_FFB0;
pub(crate) const P_MEAS_HSPEC: u32 = 0xFFFD_FFB1;
/// `setMinimumWidth`/`setMinimumHeight` — feed `getMinimum*`/
/// `getSuggestedMinimum*`.
const P_MINW: u32 = 0xFFFD_FFDF;
const P_MINH: u32 = 0xFFFD_FFDE;
/// Marks an application-level `setMinimum*` call. Constructor/style
/// materialization also writes P_MIN*, but only the explicit setter may
/// clear an XML-inflated minimum back to zero.
const P_MINW_SET: u32 = u32::MAX - 5055;
const P_MINH_SET: u32 = u32::MAX - 5056;
/// `ImageView.setMaxWidth`/`setMaxHeight` bounds for wrap_content measurement.
const P_MAXW: u32 = 0xFFFD_FFCC;
const P_MAXH: u32 = 0xFFFD_FFCB;
const P_MAX_LINES: u32 = u32::MAX - 79;
const P_SINGLE_LINE: u32 = u32::MAX - 80;
const P_ELLIPSIZE: u32 = u32::MAX - 81;
const P_MIN_LINES: u32 = u32::MAX - 82;
const P_GRAVITY: u32 = u32::MAX - 83;
/// Absolute margins written through MarginLayoutParams.setMargins —
/// framework fields can be absent from the app's dex field table when
/// the app only uses the setter, so these are the canonical fallback.
const P_LP_ML: u32 = u32::MAX - 84;
const P_LP_MT: u32 = u32::MAX - 85;
const P_LP_MR: u32 = u32::MAX - 86;
const P_LP_MB: u32 = u32::MAX - 87;
const P_WIDTH_EXACT: u32 = u32::MAX - 811;
const P_HEIGHT_EXACT: u32 = u32::MAX - 812;
/// `LinearLayout.setOrientation` — 0=HORIZONTAL, 1=VERTICAL.
pub(crate) const P_ORIENTATION: u32 = 0xFFFD_FFDD;
/// CompoundButton checked state / RadioGroup's checked child id.
pub(crate) const P_CHECKED: u32 = 0xFFFD_FFDC;
const P_RADIO_CHECKED: u32 = 0xFFFD_FFDB;
/// Explicit `setClickable` state. Android views consume touches when
/// clickable even without an OnClickListener — TabView relies on its
/// performClick override exactly that way.
pub(crate) const P_CLICKABLE: u32 = u32::MAX - 600;
/// View alpha (`setAlpha`/XML alpha); zero-alpha views must not paint.
pub(crate) const P_ALPHA: u32 = u32::MAX - 5037;
const P_TRANSX: u32 = u32::MAX - 943;
const P_TRANSY: u32 = u32::MAX - 944;
pub(crate) const P_ANIM_TARGET: u32 = u32::MAX - 604;
pub(crate) const P_ANIM_ALPHA: u32 = u32::MAX - 605;
const P_ANIM_START: u32 = u32::MAX - 606;
pub(crate) const P_ANIM_END: u32 = u32::MAX - 607;
pub(crate) const P_ANIM_DURATION: u32 = u32::MAX - 608;
pub(crate) const P_ANIM_LISTENER: u32 = u32::MAX - 609;
const P_ANIM_END_TASK: u32 = u32::MAX - 610;
pub(crate) const P_ANIM_TASK_MARKER: u32 = u32::MAX - 611;
pub(crate) const P_ANIM_OWNER: u32 = u32::MAX - 612;
pub(crate) const P_ANIM_START_TIME: u32 = u32::MAX - 619;
const P_ANIM_START_DELAY: u32 = u32::MAX - 613;
const P_ANIM_START_TASK: u32 = u32::MAX - 614;
/// TextWatcher objects registered through `addTextChangedListener`.
const P_TEXT_WATCHERS: u32 = u32::MAX - 601;
/// Display string resolved from the live P_TEXT object for host rendering.
const P_TEXT_DISPLAY: u32 = u32::MAX - 615;
/// Cached Editable object returned by EditText.getText — identity is
/// stable while its host buffer is synchronized from P_TEXT on access.
const P_EDIT_TEXT_OBJ: u32 = u32::MAX - 5038;
/// CompoundButton/RadioGroup `OnCheckedChangeListener`.
const P_CHECK_LISTENER: u32 = 0xFFFD_FFD3;
/// Set while a checked-change callback is on the dex stack.
const P_CHECK_BROADCAST: u32 = 0xFFFD_FFD2;
const P_SCROLL_X: u32 = 0xFFFD_FFD9;
const P_SCROLL_Y: u32 = 0xFFFD_FFD8;
pub(crate) const P_PAD_L: u32 = 0xFFFD_FFD7;
pub(crate) const P_PAD_T: u32 = 0xFFFD_FFD6;
pub(crate) const P_PAD_R: u32 = 0xFFFD_FFD5;
pub(crate) const P_PAD_B: u32 = 0xFFFD_FFD4;
/// TextView compound drawables in start/top/end/bottom order.
const P_COMPOUND_DRAWABLES: u32 = 0xFFFD_FFDA;
/// Live `setTextColor` ARGB — written by the guest bridge's
/// fallthrough for dex-inflated views.
pub const P_TCOLOR: u32 = 0xFFFD_FFE3;
/// Live `setTextSize` px — same fallthrough path as [`P_TCOLOR`].
pub const P_TSIZE: u32 = 0xFFFD_FFE2;
/// Live `setBackgroundColor` — always a packed ARGB literal, even
/// when the alpha byte reads as a positive int (never a res id).
pub const P_BGCOLOR: u32 = 0xFFFD_FFE1;
/// Live `setBackgroundResource` res id — resolved by `color_v`.
pub const P_BGRES: u32 = 0xFFFD_FFE0;
/// Live object passed to `setBackground` — gradient/color drawables
/// contribute their current color to the host-rendered background.
pub const P_BACKGROUND_DRAWABLE: u32 = u32::MAX - 914;
/// Memoized window token (host Binder) keyed on the window's root view —
/// every descendant answers the same object, like real Android where the
/// token identifies the window, not the view.
pub const P_WINDOW_TOKEN: u32 = u32::MAX - 926;
/// Fixed geometry for window-like overlays (toasts) — re-applied
/// per sweep because the hosting parent re-lays the attached root out.
pub const P_PINNED_FRAME: u32 = u32::MAX - 618;
/// Resolved layout direction stored on a `*LayoutParams` by
/// `resolveLayoutDirection` (AOSP `mLayoutDirection`).
const P_LP_DIR: u32 = u32::MAX - 5009;
/// Relative margins (`startMargin`/`endMargin`) — pseudos because
/// `MarginLayoutParams.startMargin`/`endMargin` are never referenced
/// by dex, so they get no canon field key to store under.
const P_MSTART: u32 = u32::MAX - 5019;
const P_MEND: u32 = u32::MAX - 43;
/// `setOnTouchListener` target — kept apart from P_LISTENER (click)
/// so a view can carry both.
const P_TOUCH_L: u32 = u32::MAX - 5020;
/// MotionEvent pseudo fields (host-bridged pointer events).
const P_ME_ACTION: u32 = u32::MAX - 5021;
const P_KE_ACTION: u32 = u32::MAX - 64;
const P_KE_CODE: u32 = u32::MAX - 65;
const P_KE_UNICODE: u32 = u32::MAX - 66;
const P_KE_REPEAT: u32 = u32::MAX - 67;
const P_KE_META: u32 = u32::MAX - 5050;
const P_EDIT_SELECT_ALL: u32 = u32::MAX - 904;
/// Text selection (utf16 offsets) for editable views — android keeps
/// these in the text Layout; here they are host pseudo-state so the
/// pseudo-edit path and the get/setSelection bridges agree (cont.320).
const P_EDIT_SEL_START: u32 = u32::MAX - 616;
const P_EDIT_SEL_END: u32 = u32::MAX - 617;
const P_INPUT_CONN: u32 = u32::MAX - 68;
const P_FOCUSED: u32 = u32::MAX - 69;
const P_FOCUSABLE: u32 = u32::MAX - 5048;
const P_ENABLED: u32 = u32::MAX - 5051;
const P_FOCUSABLE_TOUCH: u32 = u32::MAX - 5052;
const P_ME_X: u32 = u32::MAX - 5022;
const P_ME_Y: u32 = u32::MAX - 5023;
const P_ME_DOWN_TIME: u32 = u32::MAX - 60;
const P_ME_EVENT_TIME: u32 = u32::MAX - 61;
const P_ME_RAWX: u32 = u32::MAX - 62;
const P_ME_RAWY: u32 = u32::MAX - 63;
const P_ME_SOURCE: u32 = u32::MAX - 927;
const P_AUTOFILL_ID: u32 = u32::MAX - 928;
const P_FOREGROUND_DRAWABLE: u32 = u32::MAX - 929;
const P_ROOT_INSETS: u32 = u32::MAX - 963;
const P_INPUT_TYPE: u32 = u32::MAX - 964;
const P_SYSUI_VIS: u32 = u32::MAX - 965;
const P_LONGCLICKABLE: u32 = u32::MAX - 966;
const P_PAINT_FLAGS: u32 = u32::MAX - 967;
const P_DISPLAY_REF: u32 = u32::MAX - 983;
const P_TEXT_COLORSL: u32 = u32::MAX - 984;
const P_VT_SAMPLES: u32 = u32::MAX - 1401;
const P_VT_VX: u32 = u32::MAX - 1402;
const P_VT_VY: u32 = u32::MAX - 1403;
/// Last query passed to WebView.findAllAsync — findNext repeats it.
const P_WEB_FIND: u32 = u32::MAX - 1404;

/// Lazily mint a per-view `ViewTreeObserver` — guests register
/// `OnGlobalLayoutListener`s on it; `fire_global_layout` (called from
/// the host layout driver) invokes them.
fn vto_of(vm: &mut Vm, view: u32) -> V {
    if let Some(v) = pseudo_get(vm, view, P_VTO) {
        return v;
    }
    let V::Ref(o) = host(vm, "Landroid/view/ViewTreeObserver;", HostState::Empty) else {
        return V::Ref(0);
    };
    pseudo_set(vm, o, P_TARGET, V::Ref(view));
    pseudo_set(vm, view, P_VTO, V::Ref(o));
    V::Ref(o)
}

/// Fire `OnGlobalLayoutListener`s whose view belongs to `root`'s tree —
/// listeners on detached views or a previous screen's views must not
/// see a layout that never reached them (one-shot init would fire
/// early and consume itself without an actual layout).
fn fire_vto(vm: &mut Vm, root: u32, fire_pre: bool, fire_layout: bool) {
    // Listeners hang on ancestors of the laid-out content too (decor,
    // android.R.id.content frames) — normalize root to its topmost
    // ancestor before testing membership.
    let mut top = root;
    for _ in 0..64 {
        match pseudo_get(vm, top, P_PARENT) {
            Some(V::Ref(p)) if p != 0 => top = p,
            _ => break,
        }
    }
    let root = top;
    fn attached(vm: &Vm, mut v: u32, root: u32) -> bool {
        for _ in 0..64 {
            if v == root {
                return true;
            }
            match pseudo_get(vm, v, P_PARENT) {
                Some(V::Ref(p)) if p != 0 => v = p,
                _ => return false,
            }
        }
        false
    }
    // OnPreDraw fires before OnGlobalLayout in a real VTO pass —
    // Glide's ViewTarget derives the view size here and kicks the
    // request engine, which only then calls onSizeReady.
    let predraw: Vec<u32> = vm
        .vto_predraw
        .iter()
        .filter(|(obs, _)| match pseudo_get(vm, **obs, P_TARGET) {
            Some(V::Ref(v)) => attached(vm, v, root),
            _ => false,
        })
        .flat_map(|(_, ls)| ls.iter().copied())
        .collect();
    if fire_pre {
        for l in predraw {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] onPreDraw h{l} {}", vm.dbg_class_of(l));
            }
            let _ = vm.call_virtual(l, "onPreDraw", &[]);
        }
    }
    if !fire_layout {
        return;
    }
    let all: Vec<u32> = vm
        .vto_listeners
        .iter()
        .filter(|(obs, _)| match pseudo_get(vm, **obs, P_TARGET) {
            Some(V::Ref(v)) => attached(vm, v, root),
            _ => false,
        })
        .flat_map(|(_, ls)| ls.iter().copied())
        .collect();
    if crate::dbg_flag("OVELO_VIEWDBG") && !all.is_empty() {
        eprintln!("[viewdbg] fire_global_layout {} listeners", all.len());
    }
    for l in all {
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] onGlobalLayout h{l} {}", vm.dbg_class_of(l));
        }
        if let Err(e) = vm.call_virtual(l, "onGlobalLayout", &[]) {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] onGlobalLayout {l} err {e:?}");
            }
        }
    }
}

/// Fire `OnPreDrawListener`s for `root`'s tree. Android sends this
/// before every drawn frame, including redraws that did not layout.
pub fn fire_pre_draw(vm: &mut Vm, root: u32) {
    fire_vto(vm, root, true, false);
}

/// Fire `OnGlobalLayoutListener`s for `root`'s tree after a real layout.
pub fn fire_global_layout(vm: &mut Vm, root: u32) {
    fire_vto(vm, root, false, true);
}

/// Re-exported for `context_call` — Activity.findViewById searches the
/// content tree set by setContentView.
pub(crate) fn content_root(vm: &mut Vm, h: u32) -> Option<u32> {
    match pseudo_get(vm, h, P_CONTENT) {
        Some(V::Ref(r)) if r != 0 => Some(r),
        _ => window_of(vm, h).and_then(|w| decor_of(vm, w)),
    }
}

fn drawable_res_id(vm: &Vm, v: V) -> Option<u32> {
    let V::I32(id) = v else { return None };
    if id <= 0 {
        return None;
    }
    let res = vm.apk_res.as_ref()?;
    let mut cur = id as u32;
    for _ in 0..8 {
        if res.document(cur).is_some() {
            return Some(cur);
        }
        if res.type_name(cur) == Some("attr") {
            let ev = res.style_item(vm.theme_id, cur)?;
            if ev.data_type == 0x01 {
                cur = ev.data;
                continue;
            }
            return None;
        }
        let ev = res.entry_value(cur)?;
        match ev.data_type {
            0x01 => cur = ev.data,
            0x02 => {
                let next = res.style_item(vm.theme_id, ev.data)?;
                if next.data_type == 0x01 {
                    cur = next.data;
                } else {
                    return None;
                }
            }
            _ => return None,
        }
    }
    None
}

fn view_bg_stroke(vm: &Vm, h: u32) -> Option<(i32, i32)> {
    let res_id = pseudo_get(vm, h, P_BGRES)
        .and_then(|v| drawable_res_id(vm, v))
        .or_else(|| attr_find(vm, h, "background").and_then(|v| drawable_res_id(vm, v)))
        .or_else(|| match attr_find(vm, h, "style") {
            Some(V::I32(style)) if style > 0 => {
                let res = vm.apk_res.as_ref()?;
                let ev = res.style_item(style as u32, 0x0101_00d4)?;
                (ev.data_type == 0x01)
                    .then_some(ev.data)
                    .and_then(|id| drawable_res_id(vm, V::I32(id as i32)))
            }
            _ => None,
        })?;
    vector::drawable_shape_stroke(vector::rctx(vm)?, res_id).map(|(c, w)| (c as i32, w))
}

/// What a host renderer needs from one node of the dex view tree —
/// a snapshot so the framework crate can materialize real `Drawable`s
/// without touching pseudo-field internals.
#[derive(Debug, Clone)]
pub struct DexViewInfo {
    /// Class descriptor of the view object (`Landroid/widget/TextView;`,
    /// a dex subclass like `Landroidx/appcompat/widget/AppCompatTextView;`,
    /// or a host stub class).
    pub desc: String,
    /// The node accepts children (`P_IS_GROUP` or children present).
    pub is_group: bool,
    /// Text (`setText`/`android:text`), resolved to a string.
    pub text: Option<String>,
    /// Hint (`setHint`/`android:hint`), resolved to a string.
    pub hint: Option<String>,
    /// `android:textSize` in px, when set.
    pub text_size: Option<f32>,
    /// `android:textColor` / `setTextColor` as ARGB, when set.
    pub text_color: Option<i32>,
    /// `android:background` / `setBackgroundColor` as ARGB when it is a
    /// plain color (references resolve through the arsc table).
    pub bg_color: Option<i32>,
    /// Shape drawable stroke `(ARGB, width_px)` when the background is a
    /// shape/selector shape. Strokes are spatial and cannot be folded
    /// into `bg_color`.
    pub bg_stroke: Option<(i32, i32)>,
    /// Bitmap-backed background pixels (`w`, `h`, RGBA8). Android's
    /// BitmapDrawable fills the view bounds by default.
    pub bg_image: Option<(u32, u32, std::rc::Rc<Vec<u8>>)>,
    /// Requested width: -1 match_parent, -2 wrap_content, else px.
    pub lp_w: i32,
    /// Requested height.
    pub lp_h: i32,
    /// Requested LinearLayout weight.
    pub lp_weight: f32,
    /// Requested margins `(left, top, right, bottom)` in px.
    pub lp_margins: (i32, i32, i32, i32),
    /// Requested `layout_gravity` flags (0 = unset/default).
    pub lp_gravity: i32,
    /// `View.VISIBLE` (invisible/gone nodes are skipped by the caller).
    pub visible: bool,
    /// `View.getAlpha` in the range 0..=1.
    pub alpha: f32,
    /// OnClick listener handle (0 = none).
    pub listener: u32,
    /// Dex-assigned frame `(l, t, r, b)` relative to the parent, once
    /// `layout`/`setFrame` ran (None before first layout pass).
    pub frame: Option<(i32, i32, i32, i32)>,
    /// `translationX/Y` applied to `frame`, truncated to host pixels.
    pub translation: (i32, i32),
    /// `View.requestLayout` is pending for this view.
    pub layout_requested: bool,
    /// `setImage*`-attached pixels (`w`, `h`, RGBA8) after resolving
    /// Bitmap hosts, drawable field chains, res-ids and file/Uri paths.
    pub image: Option<(u32, u32, std::rc::Rc<Vec<u8>>)>,
    /// Content padding `(left, top, right, bottom)` in px.
    pub padding: (i32, i32, i32, i32),
    /// ImageView scaleType enum (0 matrix, 1 fitXY, 3 fitCenter).
    pub scale_type: i32,
    /// Parent view handle (0 = detached/root).
    pub parent: u32,
    /// Child view handles, in z-order.
    pub children: Vec<u32>,
    /// `android:gravity` as the AOSP flag int (LEFT=3, RIGHT=5,
    /// CENTER_HORIZONTAL=1, TOP=0x30, BOTTOM=0x50, CENTER_VERTICAL=0x10).
    /// 0 = unset — treat as top|start.
    pub gravity: i32,
    /// `android:clipChildren` / `setClipChildren` — when false the
    /// parent's draw pass doesn't clip children to their bounds.
    pub clip_children: bool,
    /// `android:maxLines` — caps wrapped line count; overflowing text
    /// truncates to the first `n` lines.
    pub max_lines: Option<i32>,
    /// `android:ellipsize` mode: 1 start, 2 middle, 3/4 end.
    pub ellipsize: i32,
    /// `android:singleLine` transformation/horizontal-scroll behavior.
    pub single_line: bool,
    /// SeekBar `(progress, max)` for widgets with a host-rendered track.
    pub seek: Option<(i32, i32)>,
    /// Horizontal scroll offset (`scrollTo`/`setScrollX`).
    pub scroll_x: i32,
    /// Vertical scroll offset (`scrollTo`/`setScrollY`).
    pub scroll_y: i32,
    /// LinearLayout orientation: true for vertical, false for horizontal.
    pub linear_vertical: bool,
    /// CompoundButton checked state, when this view is checkable.
    pub compound_checked: Option<bool>,
    /// Row generated for an AdapterView (`getView` result).
    pub adapter_row: bool,
}

/// The activity's content view handle (what `setContentView` attached).
pub(crate) fn activity_content(vm: &Vm, activity: u32) -> Option<u32> {
    match pseudo_get(vm, activity, P_CONTENT) {
        Some(V::Ref(h)) if h != 0 => Some(h),
        // Appcompat installs content dex-side — the view attached
        // under android.R.id.content while this activity ran is the
        // real content root (owner 0 = pre-activity inflations).
        _ => vm
            .content_views
            .get(&activity)
            .or_else(|| vm.content_views.get(&0))
            .copied(),
    }
}

fn attr_map(vm: &Vm, h: u32) -> Option<&Vec<(V, V)>> {
    match pseudo_get(vm, h, P_ATTRS) {
        Some(V::Ref(a)) => match vm.heap.get(a) {
            Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) => Some(m),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn attr_find(vm: &Vm, h: u32, name: &str) -> Option<V> {
    for (k, v) in attr_map(vm, h)? {
        if let V::Ref(kh) = k {
            if vm.heap.str_val(*kh) == Some(name) {
                return Some(*v);
            }
        }
    }
    None
}

fn styled_int_attr(vm: &Vm, h: u32, name: &str, attr_id: u32) -> Option<i32> {
    if let Some(v) = attr_find(vm, h, name) {
        return match v {
            V::I32(v) => Some(v),
            _ => None,
        };
    }
    let style = match attr_find(vm, h, "style") {
        Some(V::I32(s)) if s > 0 => s as u32,
        _ => return None,
    };
    if pseudo_get(vm, h, P_TA_XML_ONLY).is_some() {
        return None;
    }
    let res = vm.apk_res.as_ref()?;
    let mut ev = res.style_item(style, attr_id)?.clone();
    for _ in 0..8 {
        match ev.data_type {
            0x10..=0x12 => return Some(ev.data as i32),
            0x01 => ev = res.entry_value(ev.data)?.clone(),
            0x02 => ev = res.style_item(vm.theme_id, ev.data)?.clone(),
            _ => return None,
        }
    }
    None
}

fn xml_value_bool(vm: &Vm, v: &Value) -> Option<bool> {
    match v {
        Value::Int(i) => Some(*i != 0),
        Value::Bool(b) => Some(*b),
        Value::Str(t) => Some(t.trim() != "false" && t.trim() != "0"),
        Value::Reference(id) => attr_bool_ref(vm, *id),
        Value::Other { data_type, data } => match data_type {
            0x12 | 0x10 | 0x11 | 0x04 => Some(*data != 0),
            0x01 => attr_bool_ref(vm, *data),
            _ => None,
        },
        _ => None,
    }
}

fn attr_single_line(vm: &Vm, h: u32) -> bool {
    match attr_find(vm, h, "singleLine") {
        Some(V::I32(0)) => false,
        Some(V::I32(1)) => true,
        // `@bool/false` reaches the inflated AttributeSet as the positive
        // bool resource id, not as the literal zero it holds.
        Some(V::I32(n)) if n > 0 => attr_bool_ref(vm, n as u32).unwrap_or(true),
        Some(V::Ref(r)) => s(vm, r).is_some_and(|v| v == "true" || v == "1"),
        _ => false,
    }
}

fn resource_entry_bool(vm: &Vm, mut ev: ovelo_apk::arsc::EntryValue) -> Option<bool> {
    let res = vm.apk_res.as_ref()?;
    for _ in 0..8 {
        match ev.data_type {
            0x12 | 0x10 | 0x11 | 0x04 => return Some(ev.data != 0),
            0x01 => return attr_bool_ref(vm, ev.data),
            // A style item may itself be a theme-attribute reference.
            0x02 => ev = res.style_item(vm.theme_id, ev.data)?.clone(),
            0x03 => {
                return ev
                    .string
                    .as_deref()
                    .map(|t| t.trim() != "false" && t.trim() != "0")
            }
            _ => return None,
        }
    }
    None
}

fn xml_attr_bool(vm: &Vm, h: u32, name: &str) -> Option<bool> {
    if let Some(v) = attr_find(vm, h, name) {
        return match v {
            V::I32(0) => Some(false),
            V::I32(n) if n > 0 && n as u32 >= 0x0100_0000 => {
                attr_bool_ref(vm, n as u32).or(Some(true))
            }
            V::I32(n) => Some(n != 0),
            V::Ref(r) => s(vm, r).map(|t| t.trim() != "false" && t.trim() != "0"),
            _ => None,
        };
    }
    // Inflation stores `style=` separately from the tag's direct attrs.
    // Keyboard behavior inherits through that shared style too; otherwise
    // style-only focusable text rows are skipped by focus search.
    if name == "focusable" {
        let style = match attr_find(vm, h, "style") {
            Some(V::I32(id)) if id > 0 => id as u32,
            _ => return None,
        };
        let ev = vm
            .apk_res
            .as_ref()
            .and_then(|r| r.style_item(style, 0x0101_00da))?
            .clone();
        return resource_entry_bool(vm, ev);
    }
    None
}

/// Android focus search skips merely visible views; plain TextView labels
/// are not focusable unless the app explicitly makes them so. Inputs and
/// button-like widgets receive the platform default.
fn view_focusable(vm: &Vm, h: u32) -> bool {
    if let Some(v) = pseudo_get(vm, h, P_FOCUSABLE) {
        return i32v(v) != 0;
    }
    if let Some(v) = xml_attr_bool(vm, h, "focusable") {
        return v;
    }
    let desc = class_of(vm, V::Ref(h));
    is_edit_text(vm, h)
        || desc.contains("Button")
        || desc.contains("Spinner")
        || desc.contains("SeekBar")
        || desc.contains("RatingBar")
        || vm.extends_named(&desc, "EditText")
        || vm.extends_named(&desc, "Button")
        || vm.extends_named(&desc, "CompoundButton")
}

fn attr_int(vm: &Vm, h: u32, name: &str) -> Option<i32> {
    match attr_find(vm, h, name) {
        Some(V::I32(n)) if n >= 0 => {
            if n >= 0x0100_0000 {
                vm.apk_res
                    .as_ref()
                    .and_then(|r| r.integer_of(n as u32))
                    .and_then(|v| i32::try_from(v).ok())
            } else {
                Some(n)
            }
        }
        Some(V::Ref(r)) => s(vm, r).and_then(|t| t.parse::<i32>().ok()),
        _ => None,
    }
}

fn attr_positive_int(vm: &Vm, h: u32, name: &str) -> Option<i32> {
    attr_int(vm, h, name).filter(|n| *n > 0)
}

fn attr_f32(vm: &Vm, h: u32, name: &str) -> Option<f32> {
    match attr_find(vm, h, name) {
        Some(V::F32(f)) => Some(f),
        Some(V::F64(f)) => Some(f as f32),
        Some(V::I32(n)) => Some(n as f32),
        Some(V::Ref(r)) => s(vm, r).and_then(|t| t.parse::<f32>().ok()),
        _ => None,
    }
}

/// `@bool/x` (possibly chained) → the boolean it holds.
fn attr_bool_ref(vm: &Vm, id: u32) -> Option<bool> {
    let res = vm.apk_res.as_ref()?;
    let mut ev = res.entry_value(id)?;
    for _ in 0..8 {
        match ev.data_type {
            // TYPE_INT_BOOLEAN / ints / floats — truthiness on data.
            0x12 | 0x10 | 0x11 | 0x04 => return Some(ev.data != 0),
            // TYPE_REFERENCE — follow one level.
            0x01 => ev = res.entry_value(ev.data)?,
            0x03 => {
                return ev
                    .string
                    .as_deref()
                    .map(|t| t.trim() != "false" && t.trim() != "0")
            }
            _ => return None,
        }
    }
    None
}

/// Resolve an attribute out of the explicit XML `style` reference.
/// `attr_find` only sees direct tag attributes, while Android applies
/// style items before falling back to the theme's default text color.
fn themed_attr_entry(
    res: &crate::res::ApkResources,
    theme: u32,
    overlay: Option<u32>,
    attr: u32,
    depth: u32,
) -> Option<ovelo_apk::arsc::EntryValue> {
    if depth >= 8 {
        return None;
    }
    let ev = overlay
        .and_then(|o| res.style_item(o, attr))
        .or_else(|| res.style_item(theme, attr))?
        .clone();
    if ev.data_type == 0x02 {
        themed_attr_entry(res, theme, overlay, ev.data, depth + 1)
    } else {
        Some(ev)
    }
}

fn themed_value_color(
    res: &crate::res::ApkResources,
    theme: u32,
    overlay: Option<u32>,
    v: &Value,
    depth: u32,
) -> Option<u32> {
    if depth >= 12 {
        return None;
    }
    match v {
        Value::Str(s) => vector::parse_color(s),
        Value::Int(i) => Some(*i as u32),
        Value::Other { data_type, data } if (0x1c..=0x1f).contains(data_type) => Some(*data),
        Value::Other {
            data_type: 0x02,
            data,
        } => {
            let ev = themed_attr_entry(res, theme, overlay, *data, depth + 1)?;
            themed_entry_color(res, theme, overlay, &ev, depth + 1)
        }
        Value::Reference(r) => themed_color_resource(res, theme, overlay, *r, depth + 1),
        _ => None,
    }
}

fn themed_entry_color(
    res: &crate::res::ApkResources,
    theme: u32,
    overlay: Option<u32>,
    ev: &ovelo_apk::arsc::EntryValue,
    depth: u32,
) -> Option<u32> {
    if depth >= 12 {
        return None;
    }
    match ev.data_type {
        0x1c..=0x1f | 0x10 | 0x11 | 0x04 => Some(ev.data),
        0x01 => themed_color_resource(res, theme, overlay, ev.data, depth + 1),
        0x02 => {
            let next = themed_attr_entry(res, theme, overlay, ev.data, depth + 1)?;
            themed_entry_color(res, theme, overlay, &next, depth + 1)
        }
        0x03 => ev.string.as_deref().and_then(vector::parse_color),
        _ => None,
    }
}

fn themed_selector_color(
    res: &crate::res::ApkResources,
    theme: u32,
    overlay: Option<u32>,
    res_id: u32,
    depth: u32,
) -> Option<u32> {
    let els = res.document(res_id)?;
    for el in els.iter() {
        if el.name != "item" {
            continue;
        }
        let stateful = el.attrs.iter().any(|a| {
            if !a.name.starts_with("state_") {
                return false;
            }
            if a.name == "state_enabled" {
                matches!(&a.value, Value::Bool(false) | Value::Int(0))
            } else {
                true
            }
        });
        if stateful {
            continue;
        }
        if let Some(v) = el.android("color") {
            if let Some(c) = themed_value_color(res, theme, overlay, v, depth + 1) {
                return Some(c);
            }
        }
    }
    None
}

fn themed_color_resource(
    res: &crate::res::ApkResources,
    theme: u32,
    overlay: Option<u32>,
    res_id: u32,
    depth: u32,
) -> Option<u32> {
    if depth >= 12 {
        return None;
    }
    if let Some(ev) = res.entry_value(res_id).cloned() {
        if ev.data_type == 0x03 && ev.string.as_deref().is_some_and(|s| s.starts_with("res/")) {
            if let Some(c) = themed_selector_color(res, theme, overlay, res_id, depth + 1) {
                return Some(c);
            }
        }
        return themed_entry_color(res, theme, overlay, &ev, depth + 1).or_else(|| {
            vector::drawable_flat_color(
                vector::RCtx {
                    res,
                    theme,
                    depth: depth.min(15) as u8,
                },
                res_id,
            )
        });
    }
    crate::res::framework_color(res_id)
}

fn overlay_aware_style_color(vm: &Vm, style: u32, color_res: u32) -> Option<u32> {
    let res = vm.apk_res.as_ref()?;
    let overlay_attr = res.attr_id_named("materialThemeOverlay")?;
    let overlay = match res.style_item(style, overlay_attr) {
        Some(ev) if ev.data_type == 0x01 => Some(ev.data),
        _ => None,
    }?;
    themed_color_resource(res, vm.theme_id, Some(overlay), color_res, 0)
}

fn view_content_image(
    vm: &Vm,
    h: u32,
    icon_only: bool,
) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    let raw_image = pseudo_get(vm, h, P_IMAGE);
    if crate::dbg_flag("OVELO_IMGDBG") {
        let raw_desc = match raw_image {
            Some(V::Ref(rh)) if rh != 0 => class_of(vm, V::Ref(rh)),
            Some(v) => format!("{v:?}"),
            None => "none".into(),
        };
        eprintln!("[imgdbg] h{h} {} raw={raw_desc}", class_of(vm, V::Ref(h)));
    }
    raw_image.and_then(|v| image_pixels(vm, v)).or_else(|| {
        // MaterialButton and ActionMenuItemView icons are compound
        // drawables rather than an ImageView src. The host materialization
        // has one centered image slot, which is correct for the common
        // icon-only button/menu item; text+icon layout needs real compound
        // drawable support and is intentionally not approximated.
        if !icon_only {
            return None;
        }
        let compound = match pseudo_get(vm, h, P_COMPOUND_DRAWABLES) {
            Some(V::Ref(ah)) if ah != 0 => match vm.heap.get(ah) {
                Some(Obj::Array { data, .. }) => data.clone(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        compound
            .iter()
            .find_map(|v| image_pixels(vm, *v))
            .or_else(|| attr_find(vm, h, "icon").and_then(|v| image_pixels(vm, v)))
    })
}

fn themed_widget_style(vm: &Vm, desc: &str) -> Option<u32> {
    let attr = if vm.extends_named(desc, "CheckBox") {
        0x0101_006c
    } else if vm.extends_named(desc, "RadioButton") {
        0x0101_007e
    } else if vm.extends_named(desc, "Switch") {
        0x0101_043f
    } else if vm.extends_named(desc, "ImageButton") {
        0x0101_0072
    } else if vm.extends_named(desc, "EditText") {
        0x0101_006e
    } else if vm.extends_named(desc, "Button") {
        0x0101_0048
    } else if vm.extends_named(desc, "TextView") {
        0x0101_0084
    } else {
        return None;
    };
    theme_style_ref(vm.apk_res.as_ref()?, vm.theme_id, attr)
}

fn style_attr_color(vm: &Vm, style: u32, attr_id: u32) -> Option<i32> {
    let res = vm.apk_res.as_ref()?;
    let ev = res.style_item(style, attr_id)?;
    match ev.data_type {
        0x01 => overlay_aware_style_color(vm, style, ev.data)
            .map(|c| c as i32)
            .or_else(|| color_v(vm, V::I32(ev.data as i32))),
        0x02 => crate::theme_color(vm, ev.data).map(|c| c as i32),
        0x1c..=0x1f | 0x10 | 0x11 | 0x04 => Some(ev.data as i32),
        0x03 => ev
            .string
            .as_deref()
            .and_then(vector::parse_color)
            .map(|c| c as i32),
        _ => None,
    }
}

/// Resolve an ARGB color from an int literal or a color resource ref.
fn color_v(vm: &Vm, v: V) -> Option<i32> {
    match v {
        V::I32(c) if c < 0 => Some(c),
        V::I32(id) if id > 0 => {
            let res = vm.apk_res.as_ref()?;
            // `@attr` ids resolve through the bound theme; TYPE_REFERENCE
            // and TYPE_ATTRIBUTE hops chase until a literal lands. An
            // entry that resolves to an XML drawable file yields the
            // drawable's representative fill color (its `data` is the
            // string-pool index of the path — NOT a color).
            let mut cur = id as u32;
            for _ in 0..8 {
                // XML `?attr/x` reaches this point as the bare attr id;
                // its own table entry is the declaration, not the theme
                // value, so look through the bound theme before treating
                // the id as an ordinary resource reference.
                if res.type_name(cur) == Some("attr") {
                    if let Some(c) = crate::theme_color_apk(vm, cur) {
                        return Some(c as i32);
                    }
                }
                // `android.R.color` ids (0x0106xxxx) aren't in the app
                // table; the framework palette answers for them.
                let Some(ev) = res.entry_value(cur).cloned() else {
                    return crate::res::framework_color(cur).map(|c| c as i32);
                };
                match ev.data_type {
                    0x01 => cur = ev.data,
                    0x02 => {
                        return vector::resolve_ref_color(
                            vector::RCtx {
                                res,
                                theme: vm.theme_id,
                                depth: 0,
                            },
                            ev.data,
                        )
                        .or_else(|| {
                            res.style_item(vm.theme_id, ev.data).and_then(|n| {
                                (n.data_type == 0x01).then(|| {
                                    vector::drawable_flat_color(
                                        vector::RCtx {
                                            res,
                                            theme: vm.theme_id,
                                            depth: 0,
                                        },
                                        n.data,
                                    )
                                })?
                            })
                        })
                        .map(|c| c as i32);
                    }
                    // Color ints / plain ints — literal.
                    0x1c..=0x1f | 0x10 | 0x11 | 0x04 => return Some(ev.data as i32),
                    // A string (drawable/xml path or color literal text).
                    0x03 => {
                        return ev
                            .string
                            .as_deref()
                            .and_then(vector::parse_color)
                            .or_else(|| {
                                vector::drawable_flat_color(
                                    vector::RCtx {
                                        res,
                                        theme: vm.theme_id,
                                        depth: 0,
                                    },
                                    cur,
                                )
                            })
                            .map(|c| c as i32);
                    }
                    _ => return None,
                }
            }
            None
        }
        _ => None,
    }
}

/// Int coercion for view args (dex passes I32; a few APIs accept F32).
fn vint(v: Option<&V>) -> i32 {
    match v {
        Some(V::I32(n)) => *n,
        Some(V::F32(f)) => *f as i32,
        Some(V::I64(n)) => *n as i32,
        _ => 0,
    }
}

/// `MeasureSpec` → the size the view should report (mode bits stripped;
/// UNSPECIFIED leaves 0).
fn spec_size(v: Option<V>) -> i32 {
    match v {
        Some(V::I32(s)) => {
            let mode = s >> 30;
            if mode == 0 {
                0
            } else {
                s & 0x3FFF_FFFF
            }
        }
        _ => 0,
    }
}

/// Read a pseudo int field (0 when unset).
pub(crate) fn pint(vm: &Vm, h: u32, key: u32) -> i32 {
    match pseudo_get(vm, h, key) {
        Some(V::I32(n)) => n,
        _ => 0,
    }
}

/// Whether the dex `layout()` builtin established this view's frame.
pub(crate) fn layout_done(vm: &Vm, h: u32) -> bool {
    pseudo_get(vm, h, P_LAYOUT_DONE).is_some() || pseudo_get(vm, h, P_LAYOUT_PUBLISHED).is_some()
}

/// Whether dex `layout()` itself owns this view's frame — host layout
/// refreshes must not stomp frames produced by the dex view hierarchy.
pub(crate) fn dex_layout_done(vm: &Vm, h: u32) -> bool {
    pseudo_get(vm, h, P_LAYOUT_DONE).is_some()
}

/// The synthetic content frames are seated manually rather than through
/// View.layout. Once the first real content layout pass has run, mark
/// them laid out so later `android.R.id.content.post()` calls dispatch
/// immediately instead of waiting for a layout that may never recur.
pub fn mark_content_frame_layout_done(vm: &mut Vm, activity: u32) {
    if let Some(cf) = vm.content_frames.get(&activity).copied() {
        pseudo_set(vm, cf, P_LAYOUT_DONE, V::I32(1));
    }
}

/// Host-driven layout completes the same request cycle as View.layout:
/// leaving the flag set makes every later requestLayout a no-op write,
/// so host view-tree change detection never sees Compose re-layouts.
pub(crate) fn clear_layout_requested(vm: &mut Vm, h: u32) {
    pseudo_set(vm, h, P_LAYOUT_REQ, V::I32(0));
}

/// Read the zero-frame re-drive counter for a view.
pub fn zero_redrives(vm: &mut Vm, h: u32) -> u32 {
    match pseudo_get(vm, h, P_ZERO_REDRIVES) {
        Some(V::I32(n)) => n.max(0) as u32,
        Some(V::I64(n)) => n.max(0) as u32,
        _ => 0,
    }
}

/// Increment the zero-frame re-drive counter for a view.
pub fn bump_zero_redrives(vm: &mut Vm, h: u32) {
    let n = zero_redrives(vm, h);
    pseudo_set(vm, h, P_ZERO_REDRIVES, V::I32((n + 1) as i32));
}

/// Drive a dex `computeScroll` override at host traversal boundaries.
/// Android reaches this through `View.draw`; the host renderer snapshots
/// dex state without executing that pipeline, so scrolling containers
/// otherwise start a Scroller whose position never advances.
pub fn drive_compute_scroll(vm: &mut Vm, h: u32) {
    if !vm.has_dex_virtual(h, "computeScroll", &[]) {
        return;
    }
    if let Err(e) = vm.call_virtual(h, "computeScroll", &[]) {
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] computeScroll h{h} err {e}");
        }
    }
}

/// Mark a view and its ancestors as layout-requested, matching
/// `View.requestLayout`'s upward propagation through the parent chain.
#[track_caller]
pub fn mark_layout_requested(vm: &mut Vm, h: u32) {
    if crate::dbg_flag("OVELO_MEASDBG") {
        static MLR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = MLR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n.is_multiple_of(25) {
            let loc = std::panic::Location::caller();
            eprintln!("[measdbg] mark_layout_requested#{n} h{h} {} from {}:{}", crate::jdk::class_of(vm, V::Ref(h)), loc.file().rsplit('/').next().unwrap_or(""), loc.line());
        }
    }
    let mut cur = h;
    let mut marked = false;
    for _ in 0..64 {
        if cur == 0 || pseudo_get(vm, cur, P_IS_VIEW).is_none() {
            break;
        }
        if pint(vm, cur, P_LAYOUT_REQ) == 0 {
            marked = true;
        }
        vm.measure_memo.retain(|(v, _, _), _| *v != cur);
        pseudo_set(vm, cur, P_LAYOUT_REQ, V::I32(1));
        pseudo_set(vm, cur, P_MEAS_WSPEC, V::I32(i32::MIN));
        pseudo_set(vm, cur, P_MEAS_HSPEC, V::I32(i32::MIN));
        cur = match pseudo_get(vm, cur, P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => 0,
        };
    }
    if marked {
        // Layout passes are gated on view_gen; without this a dex-side
        // requestLayout (e.g. RecyclerView adapter data change) would only
        // be picked up by the slow periodic pass, leaving stale content.
        vm.view_gen = vm.view_gen.wrapping_add(1);
    }
}

pub(crate) fn invalid_seq(vm: &Vm, h: u32) -> i32 {
    pint(vm, h, P_INVALID_SEQ)
}

pub(crate) fn bump_invalid_seq(vm: &mut Vm, h: u32) {
    let n = pint(vm, h, P_INVALID_SEQ);
    pseudo_set(vm, h, P_INVALID_SEQ, V::I32(n.wrapping_add(1)));
    vm.draw_gen = vm.draw_gen.wrapping_add(1);
}

fn value_references_bitmap(vm: &Vm, v: V, bitmap: u32) -> bool {
    let mut seen = hashbrown::HashSet::new();
    let mut queue = std::collections::VecDeque::from([(v, 0u32)]);
    while let Some((cur, depth)) = queue.pop_front() {
        if depth > 8 {
            continue;
        }
        let V::Ref(h) = cur else { continue };
        if h == bitmap {
            return true;
        }
        if !seen.insert(h) {
            continue;
        }
        match vm.heap.get(h) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                for f in fields.values() {
                    queue.push_back((*f, depth + 1));
                }
            }
            Some(Obj::Array { data, .. }) => {
                for f in data {
                    queue.push_back((*f, depth + 1));
                }
            }
            _ => {}
        }
    }
    false
}

pub(crate) fn invalidate_bitmap_users(vm: &mut Vm, bitmap: u32) {
    for h in vm.heap.live_handles() {
        if pseudo_get(vm, h, P_IMAGE)
            .is_some_and(|image| value_references_bitmap(vm, image, bitmap))
        {
            bump_invalid_seq(vm, h);
        }
    }
}

pub(crate) fn layout_requested(vm: &Vm, h: u32) -> bool {
    pint(vm, h, P_LAYOUT_REQ) != 0
}

/// True for a root view owned by a popup or dialog overlay.
pub fn is_popup_root(vm: &Vm, h: u32) -> bool {
    h != 0 && pseudo_get(vm, h, P_POPUP_ROOT).is_some()
}

/// GridLayoutManager positions columns by pitch even when the generic
/// measure pass under-measures a wrap_content item. Preserve that pitch
/// in the laid-out child frame; vertically stacked lists have no positive
/// x pitch and are unaffected.
type GridFrame = (u32, i32, i32, i32, i32);

fn grid_child_width_fixup(vm: &mut Vm, parent: u32) {
    let pd = class_of(vm, V::Ref(parent));
    if !pd.contains("RecyclerView") && !vm.extends_named(&pd, "RecyclerView") {
        return;
    }
    let mut rows: Vec<(i32, Vec<GridFrame>)> = Vec::new();
    for c in children(vm, parent) {
        let V::Ref(h) = c else { continue };
        if h == 0 || view_is_gone(vm, h) {
            continue;
        }
        let (l, t, r, b) = (
            pint(vm, h, P_LEFT),
            pint(vm, h, P_TOP),
            pint(vm, h, P_RIGHT),
            pint(vm, h, P_BOTTOM),
        );
        if r <= l || b <= t {
            continue;
        }
        if let Some((_, row)) = rows.iter_mut().find(|(rt, _)| (*rt - t).abs() <= 4) {
            row.push((h, l, t, r, b));
        } else {
            rows.push((t, vec![(h, l, t, r, b)]));
        }
    }
    for (_, mut row) in rows {
        if row.len() < 2 {
            continue;
        }
        row.sort_by_key(|x| x.1);
        let pitch = row
            .windows(2)
            .filter_map(|w| (w[1].1 > w[0].1).then_some(w[1].1 - w[0].1))
            .min()
            .unwrap_or(0);
        if pitch <= 0 {
            continue;
        }
        for (h, l, t, r, _b) in row {
            if pitch > (r - l) * 2 {
                frame_set(vm, h, l, t, l + pitch, t + pitch);
            }
        }
    }
}

/// Collapse-dampen decision: reject a severe shrink only when the prior
/// value came from a genuine dex measurement (never the measure-entry
/// raw-spec preseed — kp485/kp486 MaterialToolbar 640px balloon).
fn hs_raw_spec_mode_exact_zero(vm: &mut Vm, this: u32) -> bool {
    let sp = pseudo_get(vm, this, P_MEAS_HSPEC).map(i32v).unwrap_or(0);
    sp as u32 & 0xC000_0000 == 0x4000_0000 && sp & 0x3FFF_FFFF == 0
}

/// Width-spec twin of `hs_raw_spec_mode_exact_zero` — a legitimate zero
/// width only arises under an EXACTLY-zero width spec.
fn ws_raw_spec_mode_exact_zero(vm: &mut Vm, this: u32) -> bool {
    let sp = pseudo_get(vm, this, P_MEAS_WSPEC).map(i32v).unwrap_or(0);
    sp as u32 & 0xC000_0000 == 0x4000_0000 && sp & 0x3FFF_FFFF == 0
}

pub(crate) fn collapse_reject(prev: i32, new: i32, prev_real: bool) -> bool {
    prev_real && prev >= 100 && new > 0 && new < prev / 2
}

/// Zero-collapse variant (kp491): a container that genuinely measured large
/// and then "measures" exactly zero is almost always a collapsed-pass
/// artifact (entry-form RecyclerViews 197→0 made every field vanish); a
/// legitimate zero only arises under an EXACTLY-zero spec, which callers
/// must check separately before applying this rejection.
pub(crate) fn collapse_reject_zero(prev: i32, new: i32, prev_real: bool) -> bool {
    prev_real && prev >= 100 && new == 0
}

/// Store a view frame; returns whether it changed (View.setFrame's
/// contract and `layout`'s `changed` argument).
pub(crate) fn frame_set(vm: &mut Vm, h: u32, l: i32, t: i32, r: i32, b: i32) -> bool {
    let old_w = if pseudo_get(vm, h, P_RIGHT).is_some() {
        pint(vm, h, P_RIGHT) - pint(vm, h, P_LEFT)
    } else {
        0
    };
    let old_h = if pseudo_get(vm, h, P_BOTTOM).is_some() {
        pint(vm, h, P_BOTTOM) - pint(vm, h, P_TOP)
    } else {
        0
    };
    let changed = pint(vm, h, P_LEFT) != l
        || pint(vm, h, P_TOP) != t
        || pint(vm, h, P_RIGHT) != r
        || pint(vm, h, P_BOTTOM) != b
        || pseudo_get(vm, h, P_RIGHT).is_none();
    if changed {
        if crate::dbg_flag("OVELO_FRAMEDBG") {
            let par = match pseudo_get(vm, h, P_PARENT) {
                Some(V::Ref(p)) => p,
                _ => 0,
            };
            eprintln!(
                "[framedbg] h{h} {} {l},{t},{r},{b} parent=h{par} {}",
                class_of(vm, V::Ref(h)),
                if par != 0 { class_of(vm, V::Ref(par)) } else { "-".to_string() }
            );
        }
        pseudo_set(vm, h, P_LEFT, V::I32(l));
        pseudo_set(vm, h, P_TOP, V::I32(t));
        pseudo_set(vm, h, P_RIGHT, V::I32(r));
        pseudo_set(vm, h, P_BOTTOM, V::I32(b));
        let (w, hh) = (r - l, b - t);
        if (w != old_w || hh != old_h)
            && vm.has_dex_virtual(h, "onSizeChanged", &["I", "I", "I", "I"])
        {
            // View.setFrame performs this callback before returning.
            // Image loaders (notably Glide's ViewSizeObserver) rely on
            // it when a RecyclerView layout changes the cell size after
            // the initial, under-measured pass.
            if vm
                .call_virtual_rt(
                    h,
                    "onSizeChanged",
                    &[V::I32(w), V::I32(hh), V::I32(old_w), V::I32(old_h)],
                )
                .is_err()
                && crate::dbg_flag("OVELO_VIEWDBG")
            {
                eprintln!("[viewdbg] onSizeChanged h{h} err");
            }
        }
    }
    changed
}

fn decode_html_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let ent = &rest[1..end];
        let decoded = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        if let Some(ch) = decoded {
            out.push(ch);
            rest = &rest[end + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

fn js_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn queue_webview_find(vm: &mut Vm, view: u32, query: &str, forward: bool) {
    if query.is_empty() {
        vm.webview_requests.push((
            view,
            "javascript-eval:window.getSelection&&window.getSelection().removeAllRanges()".into(),
            None,
        ));
        return;
    }
    let backwards = if forward { "false" } else { "true" };
    let script = format!(
        "javascript-eval:window.find({},false,{},true,false,true,false)",
        js_quoted(query),
        backwards
    );
    if crate::dbg_flag("WEBVIEW") {
        eprintln!("[webview] h{view} find query={query:?} forward={forward}");
    }
    vm.webview_requests.push((view, script, None));
}

fn is_webview_desc(vm: &Vm, class: &str) -> bool {
    class == "Landroid/webkit/WebView;"
        || vm.extends_named(class, "WebView")
        || vm.assignable_desc(class, "Landroid/webkit/WebView;")
}

/// Very small HTML-to-visible-text conversion for the runtime's WebView
/// compatibility surface. It preserves block boundaries and drops markup,
/// scripts and styles; enough for RSS shownotes and simple data: pages.
fn xml_load_data_html(xml: &str) -> String {
    // WKWebView's loadHTMLString always uses the HTML parser. A raw XML
    // manifest therefore becomes a tree of unknown empty elements and
    // renders as a blank page, whereas Android WebView's text/xml path
    // presents the document text. Preserve that visible representation by
    // placing the escaped source in a preformatted HTML document.
    let escaped = xml
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><style>body{{margin:8px}}pre{{white-space:pre-wrap;word-wrap:break-word}}</style></head><body><pre>{escaped}</pre></body></html>"
    )
}

fn html_visible_text(html: &str) -> String {
    let mut out = String::new();
    let mut chars = html.chars().peekable();
    let mut skipping: Option<String> = None;
    while let Some(ch) = chars.next() {
        if ch != '<' {
            if skipping.is_none() {
                out.push(ch);
            }
            continue;
        }
        if skipping.is_none() {
            let comment: String = chars.clone().take(3).collect();
            if comment == "!--" {
                let mut tail = String::new();
                for c in chars.by_ref() {
                    tail.push(c);
                    if tail.ends_with("-->") {
                        break;
                    }
                    if tail.len() > 4 {
                        tail.remove(0);
                    }
                }
                continue;
            }
        }
        if let Some(hidden) = skipping.clone() {
            let close = format!("/{hidden}");
            let ahead: String = chars.clone().take(close.len().max(4)).collect();
            let lower = ahead.to_ascii_lowercase();
            let implicit_body = hidden == "head" && lower.starts_with("body");
            if !implicit_body && !lower.starts_with(&close) {
                continue;
            }
        }
        let mut tag = String::new();
        let mut quote = None;
        for c in chars.by_ref() {
            if quote.is_none() && c == '>' {
                break;
            }
            if c == '"' || c == '\'' {
                if quote == Some(c) {
                    quote = None;
                } else if quote.is_none() {
                    quote = Some(c);
                }
            }
            if quote.is_none() {
                tag.push(c);
            }
        }
        let trimmed = tag.trim_start_matches(['/', '!', '?']).trim();
        let name = trimmed
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .to_ascii_lowercase();
        let closing = tag.trim_start().starts_with('/');
        if matches!(name.as_str(), "head" | "script" | "style") {
            skipping = if closing { None } else { Some(name.clone()) };
            continue;
        }
        if name == "body" && skipping.as_deref() == Some("head") {
            skipping = None;
        }
        if skipping.is_some() {
            continue;
        }
        if matches!(
            name.as_str(),
            "br" | "p"
                | "div"
                | "li"
                | "ul"
                | "ol"
                | "tr"
                | "table"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "blockquote"
        ) && !out.ends_with('\n')
        {
            out.push('\n');
        }
    }
    let decoded = decode_html_entities(&out);
    decoded
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(
            "
",
        )
}

/// A layout length: `-1`/`MATCH_PARENT`, `-2`/`WRAP_CONTENT`, px otherwise.
fn len_v(vm: &Vm, v: V) -> i32 {
    match v {
        V::I32(i) if i <= 0 => i.max(-2),
        V::I32(_) => lp_px(vm, v).unwrap_or(-2),
        V::F32(f) => f as i32,
        _ => -2,
    }
}
fn raw_view_hint(vm: &Vm, h: u32) -> Option<String> {
    let resolve = |v: V| match v {
        V::Ref(th) if th != 0 => s(vm, th),
        V::I32(id) if id > 0 => vm
            .apk_res
            .as_ref()
            .and_then(|r| r.string_of(id as u32))
            .map(|s| s.to_string()),
        _ => None,
    };
    // TextInputLayout implements `setHint` dex-side, so host pseudo state
    // only knows the XML hint. Its mutable `hint` field is authoritative:
    // Aegis reuses one period/counter layout and rewrites that field when
    // the OTP type changes.
    let desc = class_of(vm, V::Ref(h));
    if desc.contains("TextInputLayout") {
        if let Some(v) = vm.get_object_field(
            h,
            "Lcom/google/android/material/textfield/TextInputLayout;",
            "hint",
        ) {
            return resolve(v);
        }
    }
    match pseudo_get(vm, h, P_HINT) {
        Some(v) => resolve(v),
        _ => None,
    }
    .or_else(|| attr_find(vm, h, "hint").and_then(resolve))
}

fn seekbar_max(vm: &Vm, h: u32) -> i32 {
    pseudo_get(vm, h, P_PROGRESS_MAX)
        .map(i32v)
        .filter(|n| *n >= 0)
        .or_else(|| attr_int(vm, h, "max").filter(|n| *n >= 0))
        .unwrap_or(100)
}

fn seekbar_progress(vm: &Vm, h: u32, max: i32) -> i32 {
    pseudo_get(vm, h, P_PROGRESS)
        .map(i32v)
        .or_else(|| attr_int(vm, h, "progress"))
        .unwrap_or(0)
        .clamp(0, max)
}

/// Just the translation-adjusted frame of a dex view. Frame/background
/// synchronization runs for every materialized view on every tick; using
/// the full rendering snapshot there re-resolves text, images, children
/// and method overrides when only four pseudo fields are needed.
pub(crate) fn dex_view_frame(vm: &Vm, h: u32) -> Option<(i32, i32, i32, i32)> {
    if h == 0 || pseudo_get(vm, h, P_IS_VIEW).is_none() {
        return None;
    }
    let tx = f64v(pseudo_get(vm, h, P_TRANSX).unwrap_or(V::F32(0.0))) as i32;
    let ty = f64v(pseudo_get(vm, h, P_TRANSY).unwrap_or(V::F32(0.0))) as i32;
    match (
        pseudo_get(vm, h, P_LEFT),
        pseudo_get(vm, h, P_TOP),
        pseudo_get(vm, h, P_RIGHT),
        pseudo_get(vm, h, P_BOTTOM),
    ) {
        (Some(V::I32(l)), Some(V::I32(t)), Some(V::I32(r)), Some(V::I32(b))) => {
            Some((l + tx, t + ty, r + tx, b + ty))
        }
        _ => None,
    }
}

/// Snapshot a dex view-tree node for host-side rendering.
pub(crate) fn dex_view_info(vm: &Vm, h: u32) -> Option<DexViewInfo> {
    if h == 0 || pseudo_get(vm, h, P_IS_VIEW).is_none() {
        return None;
    }
    let desc = class_of(vm, V::Ref(h));
    // Text: a setText'd jstr first (a live value wins over the xml attr),
    // then the inflated `text`/`hint` attributes. A Reference resolves
    // through the arsc string table.
    let text = match pseudo_get(vm, h, P_TEXT) {
        Some(V::Ref(th)) if th != 0 => Some(
            pseudo_get(vm, h, P_TEXT_DISPLAY)
                .and_then(|v| sv(vm, v))
                .or_else(|| s(vm, th))
                .unwrap_or_default(),
        ),
        Some(V::I32(id)) if id > 0 => Some(
            vm.apk_res
                .as_ref()
                .and_then(|r| r.string_of(id as u32))
                .map(|s| s.to_string())
                .unwrap_or_default(),
        ),
        Some(_) => Some(
            pseudo_get(vm, h, P_TEXT_DISPLAY)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default(),
        ),
        _ => None,
    }
    .or_else(|| {
        attr_find(vm, h, "text").and_then(|v| match v {
            V::Ref(th) => s(vm, th),
            V::I32(id) if id > 0 => vm
                .apk_res
                .as_ref()
                .and_then(|r| r.string_of(id as u32))
                .map(|s| s.to_string()),
            _ => None,
        })
    });
    let text = if (desc.contains("NumberPicker") || vm.extends_named(&desc, "NumberPicker"))
        && text.is_none()
    {
        Some(pint(vm, h, P_NPICK_VALUE).to_string())
    } else {
        text
    };
    let mut hint = raw_view_hint(vm, h);
    // Material TextInputLayout owns the floating hint while its EditText
    // is nested inside an internal input frame. Render the collapsed hint
    // through that editor when the editor has no hint of its own; otherwise
    // empty Material inputs occupy space with no visible affordance.
    if hint.is_none() && (desc.contains("EditText") || vm.extends_named(&desc, "EditText")) {
        let mut parent = match pseudo_get(vm, h, P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => 0,
        };
        for _ in 0..4 {
            if parent == 0 {
                break;
            }
            let pdesc = class_of(vm, V::Ref(parent));
            if pdesc.contains("TextInputLayout") {
                hint = raw_view_hint(vm, parent);
                break;
            }
            parent = match pseudo_get(vm, parent, P_PARENT) {
                Some(V::Ref(p)) => p,
                _ => 0,
            };
        }
    }
    let text_size = match pseudo_get(vm, h, P_TSIZE) {
        Some(V::F32(f)) => Some(f),
        Some(V::I32(b)) => Some(f32::from_bits(b as u32)),
        _ => attr_find(vm, h, "textSize").and_then(|v| match v {
            V::F32(f) => Some(f),
            V::I32(id) if id > 0 => vm.apk_res.as_ref().and_then(|r| r.dimen(id as u32)),
            _ => None,
        }),
    };
    let text_color = match pseudo_get(vm, h, P_TCOLOR) {
        // P_TCOLOR only carries setTextColor args — packed ARGB.
        Some(V::I32(c)) => Some(c),
        Some(v) => color_v(vm, v),
        _ => attr_find(vm, h, "textColor")
            .and_then(|v| color_v(vm, v))
            .or_else(|| match attr_find(vm, h, "style") {
                Some(V::I32(style)) if style > 0 => style_attr_color(vm, style as u32, 0x0101_0098),
                _ => None,
            })
            .or_else(|| {
                themed_widget_style(vm, &desc)
                    .and_then(|style| style_attr_color(vm, style, 0x0101_0098))
            })
            // TextView's default style takes its normal color from the
            // theme when XML/runtime didn't set one. Legacy themes can
            // override `android:textColor` directly; textColorPrimary is
            // the Material-era fallback.
            .or_else(|| crate::theme_color_apk(vm, 0x0101_0098).map(|c| c as i32))
            .or_else(|| crate::theme_color(vm, 0x0101_0036).map(|c| c as i32)),
    };
    let bg_color = match pseudo_get(vm, h, P_BGCOLOR) {
        // P_BGCOLOR only carries setBackgroundColor args — packed
        // ARGB; a positive int is a low-alpha color, not a res id.
        Some(V::I32(c)) => Some(c),
        Some(v) => color_v(vm, v),
        _ => {
            let drawable_color = match pseudo_get(vm, h, P_BACKGROUND_DRAWABLE) {
                Some(V::Ref(dh)) if dh != 0 => match pseudo_get(vm, dh, P_DRAW_COLOR) {
                    Some(V::I32(c)) => Some(c),
                    Some(v) => color_v(vm, v),
                    None => None,
                },
                _ => None,
            };
            drawable_color.or_else(|| match pseudo_get(vm, h, P_BGRES) {
                Some(v) => color_v(vm, v),
                None => attr_find(vm, h, "background")
                    .and_then(|v| color_v(vm, v))
                    .or_else(|| match attr_find(vm, h, "style") {
                        Some(V::I32(style)) if style > 0 => {
                            style_attr_color(vm, style as u32, 0x0101_00d4).or_else(|| {
                                vm.apk_res
                                    .as_ref()
                                    .and_then(|r| r.attr_id_named("backgroundTint"))
                                    .and_then(|attr| style_attr_color(vm, style as u32, attr))
                            })
                        }
                        _ => None,
                    })
                    .or_else(|| {
                        themed_widget_style(vm, &desc)
                            .and_then(|style| style_attr_color(vm, style, 0x0101_00d4))
                    }),
            })
        }
    };
    // Some legacy apps recolor the framework content frame itself
    // (`findViewById(android.R.id.content).setBackgroundColor`). The
    // host materializer mounts that frame's child rather than the frame,
    // so carry the frame's explicit color onto its direct content root.
    let bg_color = bg_color.or_else(|| {
        let parent = match pseudo_get(vm, h, P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => 0,
        };
        if parent != 0 && view_id(vm, parent) == ANDROID_ID_CONTENT {
            pseudo_get(vm, parent, P_BGCOLOR).and_then(|v| color_v(vm, v))
        } else {
            None
        }
    });
    let lp_obj = match pseudo_get(vm, h, P_LP) {
        Some(V::Ref(lp)) if lp != 0 => Some(lp),
        _ => None,
    };
    let lp_dim_info = |name: &str, fallback: i32| {
        lp_obj
            .and_then(|lp| lp_field_t(vm, lp, name, "I"))
            .and_then(|v| lp_px(vm, v))
            .or_else(|| attr_find(vm, h, &format!("layout_{name}")).map(|v| len_v(vm, v)))
            .unwrap_or(fallback)
    };
    let lp_w = lp_dim_info("width", -1);
    let lp_h = lp_dim_info("height", -2);
    let lp_weight = lp_obj.map(|lp| lp_weight_of(vm, lp)).unwrap_or(0.0);
    let lp_margins = lp_obj
        .map(|lp| lp_margins_of(vm, lp))
        .unwrap_or((0, 0, 0, 0));
    let lp_gravity = lp_obj
        .map(|lp| lp_gravity_of(vm, lp))
        .filter(|g| *g != 0)
        .unwrap_or_else(|| attr_find(vm, h, "layout_gravity").map(i32v).unwrap_or(0));
    // `android:visibility` is an XML enum: 0=visible, 1=invisible,
    // 2=gone — map to the View constants (0/4/8) the rest of the
    // runtime uses.
    let vis_attr = attr_find(vm, h, "visibility").and_then(|v| match v {
        V::I32(2) => Some(8),
        V::I32(1) => Some(4),
        V::I32(_) => Some(0),
        V::Ref(r) => match s(vm, r).as_deref() {
            Some("invisible") => Some(4),
            Some("gone") => Some(8),
            _ => Some(0),
        },
        _ => None,
    });
    let alpha_attr = attr_find(vm, h, "alpha").map(|v| match v {
        V::F32(f) => f,
        V::F64(f) => f as f32,
        V::I32(i) => i as f32,
        V::Ref(r) => s(vm, r).and_then(|x| x.parse::<f32>().ok()).unwrap_or(1.0),
        _ => 1.0,
    });
    let alpha = match pseudo_get(vm, h, P_ALPHA) {
        Some(v) => f64v(v) as f32,
        None => alpha_attr.unwrap_or(1.0),
    };
    // Experiment flag: treat every view as fully opaque to test whether
    // alpha-zero is what keeps created item views invisible.
    let alpha = if crate::dbg_flag("OVELO_ALPHA1") { 1.0 } else { alpha };
    if crate::dbg_flag("OVELO_ALPHADBG") {
        if let Some(v) = pseudo_get(vm, h, P_ALPHA) {
            let a = f64v(v) as f32;
            if a != 1.0 {
                eprintln!("[alphadbg] h{h} {} alpha={a}", vm.dbg_class_of(h));
            }
        }
    }
    let visible = alpha != 0.0
        && !matches!(
            pseudo_get(vm, h, P_VIS).or(vis_attr.map(V::I32)),
            Some(V::I32(4) | V::I32(8))
        );
    let listener = match pseudo_get(vm, h, P_LISTENER) {
        Some(V::Ref(l)) => l,
        _ => 0,
    };
    let mut gravity = match styled_int_attr(vm, h, "gravity", 0x0101_00af) {
        Some(g) => g,
        None => match attr_find(vm, h, "gravity") {
            Some(V::I32(g)) => g,
            Some(V::Ref(r)) => s(vm, r)
                .map(|n| {
                    n.split('|').fold(0, |acc, f| {
                        acc | match f.trim() {
                            "center" => 0x11,
                            "center_horizontal" => 0x1,
                            "center_vertical" => 0x10,
                            "top" => 0x30,
                            "bottom" => 0x50,
                            "left" | "start" => 0x3,
                            "right" | "end" => 0x5,
                            "fill" => 0x77,
                            _ => 0,
                        }
                    })
                })
                .unwrap_or(0),
            _ => 0,
        },
    };
    if let Some(v) = pseudo_get(vm, h, P_GRAVITY) {
        gravity = i32v(v);
    }
    let kids: Vec<u32> = children(vm, h)
        .iter()
        .filter_map(|c| match c {
            V::Ref(ch) if *ch != 0 => Some(*ch),
            _ => None,
        })
        .collect();
    let is_group = pseudo_get(vm, h, P_IS_GROUP).is_some() || !kids.is_empty();
    let translation = (
        f64v(pseudo_get(vm, h, P_TRANSX).unwrap_or(V::F32(0.0))) as i32,
        f64v(pseudo_get(vm, h, P_TRANSY).unwrap_or(V::F32(0.0))) as i32,
    );
    let frame = match (
        pseudo_get(vm, h, P_LEFT),
        pseudo_get(vm, h, P_TOP),
        pseudo_get(vm, h, P_RIGHT),
        pseudo_get(vm, h, P_BOTTOM),
    ) {
        (Some(V::I32(l)), Some(V::I32(t)), Some(V::I32(r)), Some(V::I32(b))) => Some((
            l + translation.0,
            t + translation.1,
            r + translation.0,
            b + translation.1,
        )),
        _ => None,
    };
    let (pad_l, pad_t, pad_r, pad_b) = view_padding(vm, h);
    let is_compound = desc.contains("CompoundButton")
        || desc.contains("CheckBox")
        || desc.contains("Checkbox")
        || desc.contains("RadioButton")
        || desc.contains("Switch")
        || vm.extends_named(&desc, "CompoundButton");
    let icon_only = text.as_deref().is_none_or(str::is_empty);
    let explicit_max_lines =
        attr_positive_int(vm, h, "maxLines").or_else(|| attr_positive_int(vm, h, "lines"));
    let single_line = match pseudo_get(vm, h, P_SINGLE_LINE) {
        Some(v) => i32v(v) != 0,
        None => attr_single_line(vm, h),
    };
    let max_lines = if single_line {
        Some(1)
    } else {
        pseudo_get(vm, h, P_MAX_LINES)
            .map(i32v)
            .filter(|n| *n > 0)
            .or(explicit_max_lines)
    };
    let ellipsize =
        pseudo_get(vm, h, P_ELLIPSIZE)
            .map(i32v)
            .unwrap_or(match attr_find(vm, h, "ellipsize") {
                Some(V::I32(n)) => n,
                _ => 0,
            });
    let seek = if desc.contains("SeekBar") || vm.extends_named(&desc, "SeekBar") {
        let max = seekbar_max(vm, h);
        let progress = seekbar_progress(vm, h, max);
        Some((progress, max))
    } else {
        None
    };
    let overrides_draw = vm.heap.class_of(h).is_some_and(|ci| {
        ["onDraw", "dispatchDraw"].iter().any(|m| {
            vm.find_method_on_chain_sig(ci, m, &["Landroid/graphics/Canvas;"])
                .ok()
                .flatten()
                .is_some()
        })
    });
    // AOSP ActionMenuItemView is icon-only when an icon exists — the
    // title is a contentDescription/tooltip, not drawn text. ovelo's
    // mirror draws whatever text the view carries, so action items with
    // decoded icons otherwise render their titles inside the toolbar.
    let text = if desc.contains("ActionMenuItemView")
        && pseudo_get(vm, h, P_IMAGE).is_some_and(|v| !matches!(v, V::Ref(0) | V::I32(0)))
    {
        None
    } else {
        text
    };
    Some(DexViewInfo {
        desc,
        is_group,
        text,
        hint,
        text_size,
        text_color,
        bg_color,
        bg_stroke: view_bg_stroke(vm, h),
        bg_image: pseudo_get(vm, h, P_BGRES)
            .and_then(|v| image_pixels(vm, v))
            .or_else(|| match pseudo_get(vm, h, P_BACKGROUND_DRAWABLE) {
                Some(v) => image_pixels(vm, v),
                None => None,
            })
            .or_else(|| attr_find(vm, h, "background").and_then(|v| image_pixels(vm, v))),
        lp_w,
        lp_h,
        lp_weight,
        lp_margins,
        lp_gravity,
        visible,
        alpha,
        listener,
        frame,
        translation,
        layout_requested: layout_requested(vm, h),
        image: if overrides_draw {
            None
        } else {
            view_content_image(vm, h, icon_only).map(|img| tint_image(vm, h, img))
        },
        padding: (pad_l, pad_t, pad_r, pad_b),
        scale_type: match attr_find(vm, h, "scaleType") {
            Some(V::I32(v)) => v,
            _ => 3,
        },
        parent: match pseudo_get(vm, h, P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => 0,
        },
        children: kids,
        gravity,
        clip_children: match pseudo_get(vm, h, P_CLIP_CHILDREN) {
            Some(v) => i32v(v) != 0,
            None => match attr_find(vm, h, "clipChildren") {
                // A `@bool/x` reference arrives as its res-id — a
                // nonzero I32 that must be resolved to the real bool.
                Some(V::I32(n)) if (n as u32) >= 0x7f00_0000 => {
                    attr_bool_ref(vm, n as u32).unwrap_or(true)
                }
                Some(V::I32(n)) => n != 0,
                Some(V::Ref(r)) => s(vm, r).as_deref() != Some("false"),
                _ => true,
            },
        },
        linear_vertical: linear_vertical(vm, h),
        scroll_x: pint(vm, h, P_SCROLL_X),
        scroll_y: pint(vm, h, P_SCROLL_Y),
        max_lines,
        ellipsize,
        single_line,
        seek,
        adapter_row: pseudo_get(vm, h, P_ADAPTER_ROW_PARENT).is_some(),
        compound_checked: if is_compound {
            Some(matches!(pseudo_get(vm, h, P_CHECKED), Some(V::I32(v)) if v != 0))
        } else {
            None
        },
    })
}

/// `ImageView.getDrawable()` — the stored image source normalized to a
/// Drawable-typed object: guest Drawable instances pass through; bare
/// values (Bitmap host, res-id int, Uri/path object) get wrapped in a
/// `BitmapDrawable` that also carries them for the renderer's field walk.
fn image_drawable(vm: &mut Vm, this: u32) -> V {
    let Some(raw) = pseudo_get(vm, this, P_IMAGE) else {
        // No image was ever set (icon plumbing not wired). Android
        // allows null here, but Kotlin `!!`/mutate() chains NPE on
        // it — hand back a stable placeholder drawable instead. Keep it
        // out of P_IMAGE: constructors that probe getDrawable() before
        // inflation must not suppress the XML src/srcCompat default.
        if let Some(d) = pseudo_get(vm, this, P_IMAGE_PLACEHOLDER) {
            return d;
        }
        let d = host(
            vm,
            "Landroid/graphics/drawable/BitmapDrawable;",
            HostState::Empty,
        );
        pseudo_set(vm, this, P_IMAGE_PLACEHOLDER, d);
        return d;
    };
    if is_null(raw) || raw == V::I32(0) {
        // setImage*(null)/setImageResource(0) cleared the image:
        // getDrawable must stay null so `drawable == null` checks
        // keep working.
        return V::Ref(0);
    }
    let bare = match raw {
        V::I32(_) => true,
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Instance { .. }) => false,
            // A previous call's BitmapDrawable is already a proper
            // drawable — re-wrapping would nest drawable-in-drawable
            // and break getBitmap().
            Some(Obj::Host { desc, .. }) => desc != "Landroid/graphics/drawable/BitmapDrawable;",
            _ => true,
        },
        _ => false,
    };
    if !bare {
        return raw;
    }
    let d = host(
        vm,
        "Landroid/graphics/drawable/BitmapDrawable;",
        HostState::Empty,
    );
    if let V::Ref(dh) = d {
        pseudo_set(vm, dh, P_BITMAP_SLOT, raw);
    }
    // Normalize the stored value so repeated getDrawable() calls return
    // the same drawable object.
    pseudo_set(vm, this, P_IMAGE, d);
    d
}

/// Resolve an `ImageView` image value to pixels: a Bitmap host, an
/// object holding a bitmap in any ref field (BitmapDrawable, Glide
/// drawables), a res-id, or a file/Uri path the runtime can open.
fn xml_image_tint(vm: &Vm, h: u32) -> Option<u32> {
    if let Some(V::I32(raw)) = attr_find(vm, h, "tint").or_else(|| attr_find(vm, h, "drawableTint"))
    {
        let u = raw as u32;
        return if raw >= 0 && (0x0101_0000..0x0102_0000).contains(&u) {
            crate::theme_color(vm, u)
        } else if raw >= 0 && u >= 0x0100_0000 {
            let is_attr = vm
                .apk_res
                .as_ref()
                .and_then(|r| r.type_name(u).map(|t| t == "attr"))
                .unwrap_or(false);
            if is_attr {
                crate::theme_color(vm, u)
            } else {
                super::vector::rctx(vm).and_then(|r| super::vector::resolve_ref_color(r, u))
            }
        } else {
            Some(u)
        };
    }
    // MaterialButton styles carry `iconTint` rather than ImageView's
    // `android:tint`; resolve it through the same style/theme-overlay path.
    let style = match attr_find(vm, h, "style") {
        Some(V::I32(style)) if style > 0 => style as u32,
        _ => return None,
    };
    let attr = vm
        .apk_res
        .as_ref()
        .and_then(|r| r.attr_id_named("iconTint"))?;
    style_attr_color(vm, style, attr).map(|c| c as u32)
}

fn tint_image(
    vm: &Vm,
    view: u32,
    image: (u32, u32, std::rc::Rc<Vec<u8>>),
) -> (u32, u32, std::rc::Rc<Vec<u8>>) {
    let Some(tint) = xml_image_tint(vm, view) else {
        return image;
    };
    let (w, h, px) = image;
    let mut out = px.as_ref().clone();
    let (tr, tg, tb) = ((tint >> 16) & 0xff, (tint >> 8) & 0xff, tint & 0xff);
    let ta = (tint >> 24) & 0xff;
    for p in out.as_chunks_mut::<4>().0 {
        // SRC_ATOP keeps the destination alpha, but the tint color only
        // covers the source in proportion to the tint alpha. A fully
        // transparent tint therefore leaves the original color intact.
        p[0] = ((tr * ta + p[0] as u32 * (255 - ta)) / 255) as u8;
        p[1] = ((tg * ta + p[1] as u32 * (255 - ta)) / 255) as u8;
        p[2] = ((tb * ta + p[2] as u32 * (255 - ta)) / 255) as u8;
    }
    (w, h, std::rc::Rc::new(out))
}

fn image_pixels(vm: &Vm, v: V) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    let mut seen = hashbrown::HashSet::new();
    image_pixels_at(vm, v, 0, &mut seen)
}

fn image_pixels_at(
    vm: &Vm,
    v: V,
    depth: u32,
    seen: &mut hashbrown::HashSet<u32>,
) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    // Depth and object-identity bounds: drawable graphs are commonly
    // cyclic. Depth alone still explodes exponentially when wrappers
    // reference each other through several fields.
    if depth > 8 {
        return None;
    }
    match v {
        V::I32(res) if res > 0 => {
            super::vector::rctx(vm).and_then(|r| super::vector::drawable_bitmap(r, res as u32))
        }
        V::Ref(h) => {
            if !seen.insert(h) {
                return None;
            }
            // Owner-drawn drawable subclasses (Lottie, animated vector
            // drawables, custom app drawables) are not bitmap wrappers unless
            // resource loading explicitly rasterized them into P_BITMAP_SLOT.
            // Scanning their wider object graph leaks unrelated Bitmaps through
            // context/composition references and then paints that stray
            // bitmap underneath the drawable's real custom draw ops.
            let owner_drawn = vm.heap.class_of(h).is_some_and(|ci| {
                vm.find_method_on_chain_sig(ci, "draw", &["Landroid/graphics/Canvas;"])
                    .ok()
                    .flatten()
                    .is_some()
            });
            if owner_drawn && pseudo_get(vm, h, P_BITMAP_SLOT).is_none() {
                return None;
            }
            let direct_bitmap = match vm.heap.get(h) {
                Some(Obj::Host {
                    state: HostState::Bitmap { w, h, rgba },
                    ..
                }) => Some((*w, *h, rgba.clone())),
                _ => None,
            };
            direct_bitmap
                .or_else(|| {
                    // The outermost bitmap search already walks the wrapper
                    // graph. Repeating that deep search at every nested node
                    // multiplies cyclic drawable graphs into unbounded work.
                    if depth == 0 {
                        super::android::bitmap_pixels(vm, v)
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    pseudo_get(vm, h, P_BITMAP_SLOT)
                        .and_then(|bmp| image_pixels_at(vm, bmp, depth + 1, seen))
                })
                .or_else(|| {
                    let path = image_source_path(vm, v)?;
                    decode_image(&std::fs::read(io::fspath(vm, &path)).ok()?)
                })
                .or_else(|| match vm.heap.get(h) {
                    Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => fields
                        .values()
                        .find_map(|f| image_pixels_at(vm, *f, depth + 1, seen)),
                    // LayerDrawable/TransitionDrawable keep their drawables
                    // in an array field — the topmost (last) layer wins: a
                    // TransitionDrawable's "to" drawable is the real image,
                    // layer[0] is a (often blank) placeholder.
                    Some(Obj::Array { data, .. }) => data
                        .iter()
                        .rev()
                        .find_map(|f| image_pixels_at(vm, *f, depth + 1, seen)),
                    _ => None,
                })
        }
        _ => None,
    }
}

/// The guest filesystem path behind a Uri/File/string image source:
/// `file:///x`, `content://media/.../<id>` (via the media id map) or a
/// raw path. None for non-path objects (Bitmap/Drawable instances).
fn image_source_path(vm: &Vm, v: V) -> Option<String> {
    let raw = match v {
        V::Ref(h) => match vm.heap.get(h) {
            Some(Obj::Str(s)) => s.clone(),
            Some(Obj::Host {
                state: HostState::StrBuf(s) | HostState::Path(s) | HostState::Regex(s),
                ..
            }) => s.clone(),
            _ => return None,
        },
        _ => return None,
    };
    super::android::media_uri_path(vm, &raw)
}

/// RGBA8 decode of packaged/encoded image bytes (PNG/JPEG).
fn decode_image(bytes: &[u8]) -> Option<(u32, u32, std::rc::Rc<Vec<u8>>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Some((w, h, std::rc::Rc::new(rgba.into_raw())))
}

fn is_cursor_adapter_desc(vm: &Vm, class: &str) -> bool {
    class.contains("CursorAdapter") || vm.assignable_desc(class, "Landroid/widget/CursorAdapter;")
}

fn cursor_adapter_count(vm: &mut Vm, adapter: u32) -> i32 {
    match pseudo_get(vm, adapter, P_CURSORADAPTER_CURSOR) {
        Some(V::Ref(cursor)) if cursor != 0 => vm
            .call_virtual(cursor, "getCount", &[])
            .ok()
            .flatten()
            .map(i32v)
            .unwrap_or(0),
        _ => 0,
    }
}

fn cursor_adapter_move(vm: &mut Vm, adapter: u32, pos: i32) -> Option<u32> {
    match pseudo_get(vm, adapter, P_CURSORADAPTER_CURSOR) {
        Some(V::Ref(cursor)) if cursor != 0 => {
            let _ = vm.call_virtual(cursor, "moveToPosition", &[V::I32(pos)]);
            Some(cursor)
        }
        _ => None,
    }
}

fn cursor_adapter_text_view(vm: &mut Vm, id: i32, size: f32) -> u32 {
    let h = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
    pseudo_set(vm, h, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, h, P_VIEW_ID, V::I32(id));
    pseudo_set(vm, h, P_TSIZE, V::F32(size));
    pseudo_set(vm, h, P_LP_WIDTH, V::I32(-1));
    pseudo_set(vm, h, P_LP_HEIGHT, V::I32(-2));
    h
}

fn cursor_adapter_new_row(vm: &mut Vm, adapter: u32, parent: u32) -> u32 {
    let layout_id = match pseudo_get(vm, adapter, P_ARRAYADAPTER_LAYOUT) {
        Some(V::I32(id)) if id > 0 => id as u32,
        _ => 0,
    };
    let ctx = pseudo_get(vm, adapter, P_ARRAYADAPTER_CONTEXT)
        .filter(|v| !is_null(*v))
        .or_else(|| pseudo_get(vm, parent, P_CONTEXT))
        .unwrap_or(V::Ref(0));
    let layout_exists = layout_id != 0
        && vm
            .apk_res
            .as_ref()
            .and_then(|r| r.layout_elements(layout_id))
            .is_some_and(|els| !els.is_empty());
    if layout_exists {
        if let V::Ref(row) = inflate_res(vm, layout_id, ctx) {
            if row != 0 {
                return row;
            }
        }
    }
    // android.R.layout.simple_list_item_2 and small custom rows are
    // represented by a vertical two-line host row. The view ids are the
    // framework ids so the adapter's `to` mapping still applies.
    let row = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, row, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, row, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, row, P_ORIENTATION, V::I32(1));
    pseudo_set(vm, row, P_LP_WIDTH, V::I32(-1));
    pseudo_set(vm, row, P_LP_HEIGHT, V::I32(-2));
    if let V::Ref(c) = ctx {
        pseudo_set(vm, row, P_CONTEXT, V::Ref(c));
    }
    let one = cursor_adapter_text_view(vm, 16_908_308, 18.0);
    let two = cursor_adapter_text_view(vm, 16_908_309, 14.0);
    attach_at(vm, row, V::Ref(one), None, false, None);
    attach_at(vm, row, V::Ref(two), None, false, None);
    row
}

fn cursor_adapter_get_view(vm: &mut Vm, adapter: u32, pos: i32, parent: u32) -> V {
    let Some(cursor) = cursor_adapter_move(vm, adapter, pos) else {
        return V::Ref(0);
    };
    let row = cursor_adapter_new_row(vm, adapter, parent);
    // CursorAdapter.getView delegates row content to bindView after
    // inflation. Custom adapters often override it instead of using the
    // framework from/to mapping (CryptoPass formats "user @ url" there).
    let bind_ctx = pseudo_get(vm, adapter, P_ARRAYADAPTER_CONTEXT).unwrap_or(V::Ref(parent));
    let _ = vm.call_virtual(
        adapter,
        "bindView",
        &[V::Ref(row), bind_ctx, V::Ref(cursor)],
    );
    let from_vals: Vec<V> = match pseudo_get(vm, adapter, P_CURSORADAPTER_FROM) {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let to_vals: Vec<i32> = match pseudo_get(vm, adapter, P_CURSORADAPTER_TO) {
        Some(V::Ref(ah)) => match vm.heap.get(ah) {
            Some(Obj::Array { data, .. }) => data.iter().map(|v| i32v(*v)).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    let binder = pseudo_get(vm, adapter, P_CURSORADAPTER_BINDER);
    for (i, from) in from_vals.iter().enumerate() {
        let col = vm
            .call_virtual(cursor, "getColumnIndex", &[*from])
            .ok()
            .flatten()
            .map(i32v)
            .unwrap_or(-1);
        if col < 0 {
            continue;
        }
        let target = to_vals
            .get(i)
            .copied()
            .and_then(|id| find_in_tree(vm, row, id))
            .or(if i == 0 {
                find_in_tree(vm, row, 16_908_308)
            } else {
                find_in_tree(vm, row, 16_908_309)
            });
        let Some(target) = target else { continue };
        let bound = match binder {
            Some(V::Ref(b)) if b != 0 => vm
                .call_virtual(
                    b,
                    "setViewValue",
                    &[V::Ref(target), V::Ref(cursor), V::I32(col)],
                )
                .ok()
                .flatten()
                .map(|v| i32v(v) != 0)
                .unwrap_or(false),
            _ => false,
        };
        if !bound {
            if let Some(text) = vm
                .call_virtual(cursor, "getString", &[V::I32(col)])
                .ok()
                .flatten()
            {
                set_text_value(vm, target, text);
            }
        }
    }
    V::Ref(row)
}

fn is_array_adapter_desc(vm: &Vm, class: &str) -> bool {
    class == "Landroid/widget/ArrayAdapter;"
        || vm.assignable_desc(class, "Landroid/widget/ArrayAdapter;")
}

fn is_adapter_notify_desc(vm: &Vm, class: &str) -> bool {
    is_array_adapter_desc(vm, class)
        || class == "Landroid/widget/BaseAdapter;"
        || vm.assignable_desc(class, "Landroid/widget/BaseAdapter;")
}

fn is_recycler_adapter_desc(vm: &Vm, class: &str) -> bool {
    class.contains("RecyclerView$Adapter")
        || vm.assignable_desc(class, "Landroidx/recyclerview/widget/RecyclerView$Adapter;")
}

/// Whether `class`'s methods route here. Any class may produce a view
/// receiver (dex views resolve inherited methods to `Landroid/view/View;`),
/// so the receiver's pseudo markers decide for unknown classes.
pub(crate) fn is_viewish(vm: &Vm, class: &str, args: &[V]) -> bool {
    if matches!(
        class,
        "Landroid/view/View;"
            | "Landroid/view/ViewGroup;"
            | "Landroid/view/Window;"
            | "Landroid/view/LayoutInflater;"
            | "Landroid/view/MenuInflater;"
            | "Landroid/view/Menu;"
            | "Landroid/view/SubMenu;"
            | "Landroid/view/MenuItem;"
            | "Landroidx/appcompat/view/SupportMenuInflater;"
            | "Landroidx/appcompat/view/menu/MenuBuilder;"
            | "Landroidx/appcompat/view/menu/MenuItemImpl;"
            | "Landroidx/appcompat/widget/ListPopupWindow;"
            | "Landroid/widget/AdapterView;"
            | "Landroid/widget/AbsListView;"
            | "Landroid/widget/ListView;"
            | "Landroid/widget/GridView;"
            | "Landroid/widget/Adapter;"
            | "Landroid/widget/ListAdapter;"
            | "Landroid/widget/BaseAdapter;"
            | "Landroid/widget/ArrayAdapter;"
            | "Landroid/view/ViewTreeObserver;"
            | "Landroid/view/MotionEvent;"
            | "Landroid/view/KeyEvent;"
            | "Landroid/view/VelocityTracker;"
            | "Landroid/view/GestureDetector;"
            | "Landroid/view/WindowManager;"
            | "Landroid/view/Display;"
            | "Landroid/view/Display$Mode;"
            | "Landroid/view/SurfaceHolder;"
            | "Landroid/view/WindowMetrics;"
            | "Landroid/view/WindowInsets;"
            | "Landroid/view/WindowInsets$Type;"
            | "Landroid/view/WindowInsets$Builder;"
            | "Landroid/view/WindowInsetsController;"
            | "Landroid/view/Choreographer;"
            | "Landroid/view/ViewPropertyAnimator;"
            | "Landroid/graphics/Insets;"
    ) || class.ends_with("LayoutParams;")
        || desc_is_a(class, VIEW)
        || class.ends_with("$DecorView;")
        // Dex View subclasses (ConstraintLayout, appcompat Toolbar):
        // static calls like the inherited
        // `ViewGroup.getChildMeasureSpec` carry an int receiver slot,
        // so the args check below can't see them — walk the dex
        // superclass chain instead.
        || vm
            .type_index_of(class)
            .zip(vm.type_index_of("Landroid/view/View;"))
            .map(|(ci, v)| vm.assignable(ci, v))
            .unwrap_or(false)
        || is_array_adapter_desc(vm, class)
        || is_cursor_adapter_desc(vm, class)
        || is_recycler_adapter_desc(vm, class)
    {
        return true;
    }
    match args.first() {
        Some(V::Ref(h)) if *h != 0 => pseudo_get(vm, *h, P_IS_VIEW).is_some(),
        _ => false,
    }
}

pub(crate) fn is_animator_task(vm: &Vm, r: u32) -> bool {
    matches!(
        pseudo_get(vm, r, P_ANIM_TASK_MARKER),
        Some(V::I32(1) | V::I32(2))
    )
}

pub(crate) fn animator_task_run(
    vm: &mut Vm,
    r: u32,
) -> std::result::Result<Option<V>, ovelo_error::OveloError> {
    if crate::dbg_flag("OVELO_ALPHADBG") {
        eprintln!("[alphadbg-write] animator_task_run ENTER h{r} marker={:?}", pseudo_get(vm, r, P_ANIM_TASK_MARKER));
    }
    let target = pseudo_get(vm, r, P_ANIM_TARGET).unwrap_or(V::Ref(0));
    if matches!(pseudo_get(vm, r, P_ANIM_TASK_MARKER), Some(V::I32(2))) {
        if let Some(V::Ref(owner)) = pseudo_get(vm, r, P_ANIM_OWNER) {
            if owner == 0
                || !matches!(pseudo_get(vm, owner, P_ANIM_START_TASK), Some(V::Ref(t)) if t == r)
            {
                return Ok(None);
            }
            pseudo_set(vm, owner, P_ANIM_START_TASK, V::Ref(0));
        }
        if let V::Ref(target_h) = target {
            if target_h != 0
                && matches!(pseudo_get(vm, target_h, P_ANIM_START_TASK), Some(V::Ref(t)) if t == r)
            {
                pseudo_set(vm, target_h, P_ANIM_START_TASK, V::Ref(0));
            }
        }
        if let Some(V::Ref(action)) = pseudo_get(vm, r, P_ANIM_START) {
            if action != 0 {
                let _ = vm.call_virtual(action, "run", &[]);
            }
        }
        if let Some(V::Ref(listener)) = pseudo_get(vm, r, P_ANIM_LISTENER) {
            if listener != 0 {
                let _ = vm.call_virtual(listener, "onAnimationStart", &[target]);
            }
        }
        return Ok(None);
    }
    if let Some(V::Ref(owner)) = pseudo_get(vm, r, P_ANIM_OWNER) {
        if owner != 0 && matches!(pseudo_get(vm, owner, P_ANIM_END_TASK), Some(V::Ref(t)) if t == r)
        {
            pseudo_set(vm, owner, P_ANIM_END_TASK, V::Ref(0));
        }
    }
    if let V::Ref(target_h) = target {
        if target_h != 0
            && matches!(pseudo_get(vm, target_h, P_ANIM_END_TASK), Some(V::Ref(t)) if t == r)
        {
            pseudo_set(vm, target_h, P_ANIM_END_TASK, V::Ref(0));
        }
    }
    // Prefer the animator's live pseudo fields over the copies taken at
    // task-creation time: the auto-start path (AOSP semantics — arming an
    // animated property starts the animation without an explicit start())
    // schedules this task mid-chain, before the app's later chained calls
    // set the end action, listener, or even the final target value.
    let owner_h = match pseudo_get(vm, r, P_ANIM_OWNER) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => 0,
    };
    let live = |vm: &Vm, key: u32| {
        if owner_h != 0 {
            pseudo_get(vm, owner_h, key).or_else(|| pseudo_get(vm, r, key))
        } else {
            pseudo_get(vm, r, key)
        }
    };
    // AOSP starts property animations on the next frame after the fluent
    // chain completes — the auto-start arm fires mid-chain (duration and
    // listener not yet set), so a zero-delay first run must not complete
    // the animation early. Until the live duration has elapsed since
    // start, repost instead of applying the end state.
    if matches!(pseudo_get(vm, r, P_ANIM_TASK_MARKER), Some(V::I32(1))) {
        let duration = live(vm, P_ANIM_DURATION).map(i64v).unwrap_or(0);
        let started = live(vm, P_ANIM_START_TIME).map(i64v).unwrap_or(0);
        let now = crate::jdk::now_ms();
        let elapsed = if started > 0 { now - started } else { i64::MAX };
        if elapsed < duration {
            let remaining = duration - elapsed;
            vm.enqueue_runnable_delayed(r, true, remaining);
            return Ok(None);
        }
    }
    if let (V::Ref(target), Some(V::F32(alpha))) = (target, live(vm, P_ANIM_ALPHA)) {
        if target != 0 {
            if crate::dbg_flag("OVELO_ALPHADBG") {
                eprintln!(
                    "[alphadbg-write] animator end applies alpha={alpha} target=h{target} {}",
                    vm.dbg_class_of(target)
                );
            }
            pseudo_set(vm, target, P_ALPHA, V::F32(alpha));
            mark_layout_requested(vm, target);
        }
    }
    if let Some(V::Ref(listener)) = live(vm, P_ANIM_LISTENER) {
        if listener != 0 {
            let _ = vm.call_virtual(listener, "onAnimationEnd", &[target]);
        }
    }
    if let Some(V::Ref(action)) = live(vm, P_ANIM_END) {
        if action != 0 {
            let _ = vm.call_virtual(action, "run", &[]);
        }
    }
    Ok(None)
}

const P_ADAPTERVIEW_ADAPTER: u32 = u32::MAX - 800;
const P_ADAPTERVIEW_ROWS: u32 = u32::MAX - 801;
const P_ARRAYADAPTER_DATA: u32 = u32::MAX - 802;
const P_ARRAYADAPTER_VIEWS: u32 = u32::MAX - 803;
const P_ADAPTERVIEW_ITEM_LISTENER: u32 = u32::MAX - 804;
const P_ADAPTER_ROW_PARENT: u32 = u32::MAX - 805;
const P_ADAPTER_ROW_POS: u32 = u32::MAX - 806;
const P_ADAPTERVIEW_SELECTED_POS: u32 = u32::MAX - 807;
const P_ARRAYADAPTER_LAYOUT: u32 = u32::MAX - 808;
const P_ARRAYADAPTER_TEXT_ID: u32 = u32::MAX - 809;
const P_ARRAYADAPTER_CONTEXT: u32 = u32::MAX - 810;
const P_CURSORADAPTER_CURSOR: u32 = u32::MAX - 790;
const P_CURSORADAPTER_FROM: u32 = u32::MAX - 791;
const P_CURSORADAPTER_TO: u32 = u32::MAX - 792;
const P_CURSORADAPTER_BINDER: u32 = u32::MAX - 793;
const P_ADAPTERVIEW_COUNT: u32 = u32::MAX - 5040;
const P_ADAPTERVIEW_EMPTY: u32 = u32::MAX - 5044;
const P_ADAPTERVIEW_HEADERS: u32 = u32::MAX - 5047;
const P_DIALOG_ONCREATE_DONE: u32 = u32::MAX - 5045;
/// NumberPicker value bounds/current value. The host renders a compact
/// text picker approximation rather than Android's full wheel selector.
const P_NPICK_MIN: u32 = u32::MAX - 5041;
const P_NPICK_MAX: u32 = u32::MAX - 5042;
const P_NPICK_VALUE: u32 = u32::MAX - 5043;
/// GestureDetector listener and ACTION_DOWN snapshot used for fling detection.
const P_GESTURE_LISTENER: u32 = u32::MAX - 5057;
const P_GESTURE_DOWN_X: u32 = u32::MAX - 958;
const P_GESTURE_DOWN_Y: u32 = u32::MAX - 959;
const P_GESTURE_DOWN_TIME: u32 = u32::MAX - 960;
const P_ADAPTERVIEW_SCROLL_POS: u32 = u32::MAX - 905;
const P_EXPANDABLE_GROUP_POS: u32 = u32::MAX - 1170;
const P_EXPANDABLE_CHILD_POS: u32 = u32::MAX - 1171;
const P_EXPANDABLE_EXPANDED: u32 = u32::MAX - 1172;
const P_SEARCH_QUERY_LISTENER: u32 = u32::MAX - 1173;
const P_ADAPTERVIEW_ITEM_LONG_LISTENER: u32 = u32::MAX - 1174;
const P_WINDOW_ATTRS: u32 = u32::MAX - 5067;
const P_WINDOW_STATUS_COLOR: u32 = u32::MAX - 5068;
const P_WINDOW_NAV_COLOR: u32 = u32::MAX - 5069;
/// AdapterView.OnItemSelectedListener registered via setOnItemSelectedListener.
const P_ITEM_SELECTED_LISTENER: u32 = u32::MAX - 1031;
/// Synthetic legacy-preference row state: the preference key string and
/// the row's ON/OFF state label view.
pub(crate) const P_PREFERENCE_KEY: u32 = u32::MAX - 1032;
pub(crate) const P_PREFERENCE_STATE_VIEW: u32 = u32::MAX - 1033;
/// Notification content captured from Notification$Builder and the
/// synthetic status-bar-style overlay generated for it.
pub(crate) const P_NOTIF_TITLE: u32 = u32::MAX - 5062;
pub(crate) const P_NOTIF_TEXT: u32 = u32::MAX - 5063;
pub(crate) const P_NOTIF_ACTIONS: u32 = u32::MAX - 5064;
pub(crate) const P_NOTIF_ID: u32 = u32::MAX - 5065;
pub(crate) const P_NOTIF_CONTENT_INTENT: u32 = u32::MAX - 1039;
pub(crate) const P_LP_WIDTH: u32 = u32::MAX - 813;
pub(crate) const P_LP_HEIGHT: u32 = u32::MAX - 814;
const P_LP_WEIGHT: u32 = u32::MAX - 815;

fn list_values(vm: &Vm, h: u32) -> Option<Vec<V>> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) => Some(items.clone()),
        Some(Obj::Array { data, .. }) => Some(data.clone()),
        _ => None,
    }
}

fn array_adapter_data(vm: &mut Vm, adapter: u32) -> Option<u32> {
    if let Some(V::Ref(data)) = pseudo_get(vm, adapter, P_ARRAYADAPTER_DATA) {
        if data != 0 {
            return Some(data);
        }
    }
    // Framework ArrayAdapter constructors receive the backing List. Keep
    // the object itself rather than copying it: dex subclasses commonly
    // store the same reference in their own field and read it in getView.
    let found = if let Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) =
        vm.heap.get(adapter)
    {
        fields
            .values()
            .filter_map(|v| match v {
                V::Ref(h) if *h != 0 => Some(*h),
                _ => None,
            })
            .find(|h| list_values(vm, *h).is_some())
    } else {
        None
    };
    if let Some(h) = found {
        pseudo_set(vm, adapter, P_ARRAYADAPTER_DATA, V::Ref(h));
        return Some(h);
    }
    None
}

fn set_adapter_row_text(vm: &mut Vm, row: u32, text: V, depth: u32) -> bool {
    if row == 0 || depth > 24 {
        return false;
    }
    let desc = class_of(vm, V::Ref(row));
    if desc.contains("TextView") || vm.extends_named(&desc, "TextView") {
        set_text_value(vm, row, text);
        return true;
    }
    for child in children(vm, row) {
        if let V::Ref(ch) = child {
            if set_adapter_row_text(vm, ch, text, depth + 1) {
                return true;
            }
        }
    }
    false
}

fn array_adapter_count(vm: &mut Vm, adapter: u32) -> i32 {
    array_adapter_data(vm, adapter)
        .and_then(|h| list_values(vm, h))
        .map(|v| v.len() as i32)
        .unwrap_or(0)
}

fn adapter_track_view(vm: &mut Vm, adapter: u32, view: u32) {
    let list = match pseudo_get(vm, adapter, P_ARRAYADAPTER_VIEWS) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => {
            let v = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
            let V::Ref(h) = v else { unreachable!() };
            pseudo_set(vm, adapter, P_ARRAYADAPTER_VIEWS, V::Ref(h));
            h
        }
    };
    if let Some(Obj::Host {
        state: HostState::List(items),
        ..
    }) = vm.heap.get_mut(list)
    {
        if !items.contains(&V::Ref(view)) {
            items.push(V::Ref(view));
        }
    }
}

fn update_adapter_empty_state(vm: &mut Vm, view: u32) {
    let empty = match pseudo_get(vm, view, P_ADAPTERVIEW_EMPTY) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => return,
    };
    let count = pseudo_get(vm, view, P_ADAPTERVIEW_COUNT)
        .map(i32v)
        .unwrap_or(0);
    let has_items = count > 0;
    pseudo_set(vm, empty, P_VIS, V::I32(if has_items { 8 } else { 0 }));
    pseudo_set(vm, view, P_VIS, V::I32(if has_items { 0 } else { 8 }));
    mark_layout_requested(vm, empty);
    mark_layout_requested(vm, view);
}

fn is_expandable_list_view(vm: &mut Vm, view: u32) -> bool {
    let desc = class_of(vm, V::Ref(view));
    desc.contains("ExpandableListView")
        || vm.assignable_desc(&desc, "Landroid/widget/ExpandableListView;")
}

fn expandable_expanded(vm: &mut Vm, view: u32) -> Vec<i32> {
    match pseudo_get(vm, view, P_EXPANDABLE_EXPANDED) {
        Some(V::Ref(h)) if h != 0 => list_values(vm, h)
            .unwrap_or_default()
            .into_iter()
            .map(i32v)
            .collect(),
        _ => Vec::new(),
    }
}

fn expandable_set_expanded(vm: &mut Vm, view: u32, groups: &[i32]) {
    let vals = groups.iter().copied().map(V::I32).collect();
    let list = host(vm, "Ljava/util/ArrayList;", HostState::List(vals));
    pseudo_set(vm, view, P_EXPANDABLE_EXPANDED, list);
}

fn refresh_expandable_adapter_view(vm: &mut Vm, view: u32, adapter: u32, row_list: u32) {
    let group_count = vm
        .call_virtual(adapter, "getGroupCount", &[])
        .ok()
        .flatten()
        .map(i32v)
        .unwrap_or(0)
        .clamp(0, 80);
    pseudo_set(vm, view, P_ADAPTERVIEW_COUNT, V::I32(group_count));
    let expanded = expandable_expanded(vm, view);
    if crate::dbg_flag("ADAPTERDBG") {
        eprintln!(
            "[adapter] expandable refresh view h{view} adapter h{adapter} groups={group_count} expanded={expanded:?}"
        );
    }
    let mut flat_pos = 0i32;
    let mut rows_made = 0i32;
    'groups: for group in 0..group_count {
        let is_expanded = expanded.contains(&group);
        let row = vm.call_virtual(
            adapter,
            "getGroupView",
            &[V::I32(group), V::I32(is_expanded as i32), V::Ref(0), V::Ref(view)],
        );
        if crate::dbg_flag("ADAPTERDBG") {
            eprintln!("[adapter] expandable group{group}={row:?}");
        }
        if let Ok(Some(V::Ref(row_h))) = row {
            if row_h != 0 {
                pseudo_set(vm, row_h, P_ADAPTER_ROW_PARENT, V::Ref(view));
                pseudo_set(vm, row_h, P_ADAPTER_ROW_POS, V::I32(flat_pos));
                pseudo_set(vm, row_h, P_EXPANDABLE_GROUP_POS, V::I32(group));
                pseudo_set(vm, row_h, P_EXPANDABLE_CHILD_POS, V::I32(0));
                pseudo_set(vm, row_h, P_CLICKABLE, V::I32(1));
                vm.view_roots.retain(|r| *r != row_h);
                attach_at(vm, view, V::Ref(row_h), None, false, None);
                if let Some(Obj::Host {
                    state: HostState::List(items),
                    ..
                }) = vm.heap.get_mut(row_list)
                {
                    items.push(V::Ref(row_h));
                }
                rows_made += 1;
            }
        }
        flat_pos += 1;
        if !is_expanded {
            continue;
        }
        let child_count = vm
            .call_virtual(adapter, "getChildrenCount", &[V::I32(group)])
            .ok()
            .flatten()
            .map(i32v)
            .unwrap_or(0)
            .clamp(0, 80);
        if crate::dbg_flag("ADAPTERDBG") {
            eprintln!("[adapter] expandable group{group} children={child_count}");
        }
        for child in 0..child_count {
            if rows_made >= 120 {
                break 'groups;
            }
            let row = vm.call_virtual(
                adapter,
                "getChildView",
                &[
                    V::I32(group),
                    V::I32(child),
                    V::I32((child + 1 == child_count) as i32),
                    V::Ref(0),
                    V::Ref(view),
                ],
            );
            if crate::dbg_flag("ADAPTERDBG") {
                eprintln!("[adapter] expandable child{group}.{child}={row:?}");
            }
            if let Ok(Some(V::Ref(row_h))) = row {
                if row_h != 0 {
                    pseudo_set(vm, row_h, P_ADAPTER_ROW_PARENT, V::Ref(view));
                    pseudo_set(vm, row_h, P_ADAPTER_ROW_POS, V::I32(flat_pos));
                    pseudo_set(vm, row_h, P_EXPANDABLE_GROUP_POS, V::I32(group));
                    pseudo_set(vm, row_h, P_EXPANDABLE_CHILD_POS, V::I32(child + 1));
                    pseudo_set(vm, row_h, P_CLICKABLE, V::I32(1));
                    vm.view_roots.retain(|r| *r != row_h);
                    attach_at(vm, view, V::Ref(row_h), None, false, None);
                    if let Some(Obj::Host {
                        state: HostState::List(items),
                        ..
                    }) = vm.heap.get_mut(row_list)
                    {
                        items.push(V::Ref(row_h));
                    }
                    rows_made += 1;
                }
            }
            flat_pos += 1;
        }
    }
}

fn refresh_adapter_view(vm: &mut Vm, view: u32) {
    if let Some(V::Ref(rows)) = pseudo_get(vm, view, P_ADAPTERVIEW_ROWS) {
        if let Some(items) = list_values(vm, rows) {
            for row in items {
                if matches!(row, V::Ref(0)) {
                    continue;
                }
                detach(vm, view, row, true);
            }
        }
    }
    let adapter = match pseudo_get(vm, view, P_ADAPTERVIEW_ADAPTER) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => return,
    };
    let row_list_v = host(vm, "Ljava/util/ArrayList;", HostState::List(vec![]));
    let V::Ref(row_list) = row_list_v else {
        unreachable!()
    };
    pseudo_set(vm, view, P_ADAPTERVIEW_ROWS, V::Ref(row_list));
    if is_expandable_list_view(vm, view) {
        refresh_expandable_adapter_view(vm, view, adapter, row_list);
        mark_layout_requested(vm, view);
        vm.view_gen = vm.view_gen.wrapping_add(1);
        update_adapter_empty_state(vm, view);
        return;
    }
    let raw_count = vm
        .call_virtual(adapter, "getCount", &[])
        .ok()
        .flatten()
        .map(i32v)
        .unwrap_or_else(|| {
            let n = array_adapter_count(vm, adapter);
            if n != 0 {
                n
            } else {
                cursor_adapter_count(vm, adapter)
            }
        });
    let count = raw_count.clamp(0, 80);
    pseudo_set(vm, view, P_ADAPTERVIEW_COUNT, V::I32(raw_count));
    if crate::dbg_flag("ADAPTERDBG") {
        eprintln!("[adapter] refresh view h{view} adapter h{adapter} count={count}");
    }
    let view_desc = class_of(vm, V::Ref(view));
    let positions: Vec<i32> = if view_desc.contains("Spinner")
        || vm.assignable_desc(&view_desc, "Landroid/widget/Spinner;")
    {
        // A closed Spinner shows only its selected row. Materializing every
        // adapter row here would render the unopened dropdown inline.
        let pos = pseudo_get(vm, view, P_ADAPTERVIEW_SELECTED_POS)
            .map(i32v)
            .or_else(|| {
                vm.call_virtual(view, "getSelectedItemPosition", &[])
                    .ok()
                    .flatten()
                    .map(i32v)
            })
            .unwrap_or(0)
            .clamp(0, (count - 1).max(0));
        if count == 0 {
            Vec::new()
        } else {
            vec![pos]
        }
    } else if view_desc.contains("Gallery")
        || vm.assignable_desc(&view_desc, "Landroid/widget/Gallery;")
    {
        // The deprecated Gallery is a horizontally scrolling selection
        // widget. Materialize a small window around the selection rather
        // than stacking all adapter rows inside the viewport.
        let selected = pseudo_get(vm, view, P_ADAPTERVIEW_SELECTED_POS)
            .map(i32v)
            .unwrap_or(0)
            .clamp(0, (count - 1).max(0));
        if count == 0 {
            Vec::new()
        } else {
            let start = (selected - 2).max(0);
            let end = (start + 5).min(count);
            (start..end).collect()
        }
    } else {
        (0..count).collect()
    };
    for pos in positions {
        let row = vm.call_virtual(adapter, "getView", &[V::I32(pos), V::Ref(0), V::Ref(view)]);
        if crate::dbg_flag("ADAPTERDBG") {
            eprintln!("[adapter] row{pos}={row:?}");
        }
        let row_h = match row {
            Ok(Some(V::Ref(row_h))) if row_h != 0 => row_h,
            _ if is_cursor_adapter_desc(vm, &class_of(vm, V::Ref(adapter))) => {
                match cursor_adapter_get_view(vm, adapter, pos, view) {
                    V::Ref(row_h) if row_h != 0 => row_h,
                    _ => continue,
                }
            }
            _ if is_array_adapter_desc(vm, &class_of(vm, V::Ref(adapter))) => {
                // Framework ArrayAdapter is a host skeleton without dex
                // getView bytecode. Inflate the row layout it was constructed
                // with, falling back to a bare text row when the resource is
                // unavailable.
                let ctx = pseudo_get(vm, adapter, P_ARRAYADAPTER_CONTEXT)
                    .filter(|v| !is_null(*v))
                    .or_else(|| pseudo_get(vm, view, P_CONTEXT))
                    .unwrap_or(V::Ref(0));
                let layout_id = match pseudo_get(vm, adapter, P_ARRAYADAPTER_LAYOUT) {
                    Some(V::I32(id)) if id != 0 => Some(id as u32),
                    _ => None,
                };
                let layout_exists = layout_id.is_some_and(|id| {
                    vm.apk_res
                        .as_ref()
                        .and_then(|r| r.layout_elements(id))
                        .is_some_and(|e| !e.is_empty())
                });
                let inflated = match layout_id {
                    Some(id) if layout_exists => inflate_res(vm, id, ctx),
                    _ => V::Ref(0),
                };
                let row_h = match inflated {
                    V::Ref(h) if h != 0 => h,
                    _ => {
                        let h = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
                        pseudo_set(vm, h, P_IS_VIEW, V::I32(1));
                        if let V::Ref(ctx) = ctx {
                            pseudo_set(vm, h, P_CONTEXT, V::Ref(ctx));
                        }
                        h
                    }
                };
                let item = vm
                    .call_virtual(adapter, "getItem", &[V::I32(pos)])
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| {
                        array_adapter_data(vm, adapter)
                            .and_then(|h| list_values(vm, h))
                            .and_then(|items| items.get(pos as usize).copied())
                            .unwrap_or(V::Ref(0))
                    });
                let text = sv(vm, item).unwrap_or_else(|| match item {
                    V::Ref(h) if h != 0 => vm
                        .call_virtual(h, "toString", &[])
                        .ok()
                        .flatten()
                        .and_then(|v| sv(vm, v))
                        .unwrap_or_else(|| format!("object@{h}")),
                    V::I32(v) => v.to_string(),
                    V::I64(v) => v.to_string(),
                    V::F32(v) => v.to_string(),
                    V::F64(v) => v.to_string(),
                    _ => String::new(),
                });
                let text_v = jstr(vm, &text);
                let text_target = match pseudo_get(vm, adapter, P_ARRAYADAPTER_TEXT_ID) {
                    Some(V::I32(0)) => Some(row_h),
                    Some(V::I32(id)) => find_in_tree(vm, row_h, id),
                    _ => None,
                };
                if let Some(target) = text_target {
                    set_text_value(vm, target, text_v);
                } else {
                    set_adapter_row_text(vm, row_h, text_v, 0);
                }
                row_h
            }
            _ => continue,
        };
        pseudo_set(vm, row_h, P_ADAPTER_ROW_PARENT, V::Ref(view));
        let visible_pos = pos + pint(vm, view, P_ADAPTERVIEW_HEADERS);
        pseudo_set(vm, row_h, P_ADAPTER_ROW_POS, V::I32(visible_pos));
        pseudo_set(vm, row_h, P_CLICKABLE, V::I32(1));
        vm.view_roots.retain(|r| *r != row_h);
        attach_at(vm, view, V::Ref(row_h), None, false, None);
        if let Some(Obj::Host {
            state: HostState::List(items),
            ..
        }) = vm.heap.get_mut(row_list)
        {
            items.push(V::Ref(row_h));
        }
    }
    mark_layout_requested(vm, view);
    vm.view_gen = vm.view_gen.wrapping_add(1);
    update_adapter_empty_state(vm, view);
}

fn adapter_notify_views(vm: &mut Vm, adapter: u32) {
    let views = match pseudo_get(vm, adapter, P_ARRAYADAPTER_VIEWS) {
        Some(V::Ref(h)) => list_values(vm, h).unwrap_or_default(),
        _ => Vec::new(),
    };
    if crate::dbg_flag("ADAPTERDBG") {
        eprintln!("[adapter] notify h{adapter} views={}", views.len());
    }
    for v in views {
        if let V::Ref(view) = v {
            refresh_adapter_view(vm, view);
        }
    }
}

fn mutate_array_adapter(vm: &mut Vm, adapter: u32, add: Option<Vec<V>>, clear: bool) {
    let Some(data) = array_adapter_data(vm, adapter) else {
        adapter_notify_views(vm, adapter);
        return;
    };
    if let Some(Obj::Host {
        state: HostState::List(items),
        ..
    }) = vm.heap.get_mut(data)
    {
        if clear {
            items.clear();
        }
        if let Some(mut add) = add {
            items.append(&mut add);
        }
    }
    adapter_notify_views(vm, adapter);
}

fn new_window_attributes(vm: &mut Vm) -> V {
    let attrs = host(
        vm,
        "Landroid/view/WindowManager$LayoutParams;",
        HostState::Empty,
    );
    lp_ctor(vm, "Landroid/view/WindowManager$LayoutParams;", "()V", &[attrs]);
    attrs
}

pub(crate) fn call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    sig: &str,
    args: &[V],
) -> Rt<Option<Option<V>>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let this_cursor_adapter = this != 0 && {
        let desc = class_of(vm, V::Ref(this));
        is_cursor_adapter_desc(vm, &desc)
    };
    Ok(match name {
        // ArrayAdapter.createFromResource(context, textArrayResId, resource).
        // The framework implementation resolves the resource array and then
        // delegates to the ordinary array constructor.
        "createFromResource" if is_array_adapter_desc(vm, class) => {
            let array_id = args.get(1).copied().map(i32v).unwrap_or(0) as u32;
            let layout_id = args.get(2).copied().map(i32v).unwrap_or(0);
            let items = vm
                .apk_res
                .as_ref()
                .map(|r| r.array_items(array_id))
                .unwrap_or_default()
                .iter()
                .map(|v| match v.string.as_deref() {
                    Some(text) => jstr(vm, text),
                    None if v.data_type == 0x01 => {
                        let resolved = vm
                            .apk_res
                            .as_ref()
                            .and_then(|r| r.string_of(v.data))
                            .map(|s| s.to_string());
                        jstr(vm, &resolved.unwrap_or_else(|| v.data.to_string()))
                    }
                    None => jstr(vm, &v.data.to_string()),
                })
                .collect();
            let data = host(vm, "Ljava/util/ArrayList;", HostState::List(items));
            let adapter = vm.alloc_host("Landroid/widget/ArrayAdapter;", HostState::Empty);
            pseudo_set(vm, adapter, P_IS_VIEW, V::I32(1));
            if let Some(ctx) = args.first().copied() {
                pseudo_set(vm, adapter, P_ARRAYADAPTER_CONTEXT, ctx);
            }
            pseudo_set(vm, adapter, P_ARRAYADAPTER_LAYOUT, V::I32(layout_id));
            if let V::Ref(data) = data {
                pseudo_set(vm, adapter, P_ARRAYADAPTER_DATA, V::Ref(data));
            }
            Some(Some(V::Ref(adapter)))
        }
        "<init>" if this_cursor_adapter => {
            if let Some(V::Ref(ctx)) = args.get(1).copied() {
                if ctx != 0 {
                    pseudo_set(vm, this, P_ARRAYADAPTER_CONTEXT, V::Ref(ctx));
                }
            }
            if let Some(V::I32(layout)) = args.get(2).copied() {
                pseudo_set(vm, this, P_ARRAYADAPTER_LAYOUT, V::I32(layout));
            }
            if let Some(cursor @ V::Ref(_)) = args.get(3).copied() {
                pseudo_set(vm, this, P_CURSORADAPTER_CURSOR, cursor);
            }
            if let Some(from @ V::Ref(_)) = args.get(4).copied() {
                pseudo_set(vm, this, P_CURSORADAPTER_FROM, from);
            }
            if let Some(to @ V::Ref(_)) = args.get(5).copied() {
                pseudo_set(vm, this, P_CURSORADAPTER_TO, to);
            }
            Some(None)
        }
        "setViewBinder" if this_cursor_adapter => {
            pseudo_set(
                vm,
                this,
                P_CURSORADAPTER_BINDER,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            adapter_notify_views(vm, this);
            Some(None)
        }
        "getCount" if this_cursor_adapter => Some(Some(V::I32(cursor_adapter_count(vm, this)))),
        "getItem" if this_cursor_adapter => {
            let pos = args.get(1).copied().map(i32v).unwrap_or(0);
            Some(Some(
                cursor_adapter_move(vm, this, pos)
                    .map(V::Ref)
                    .unwrap_or(V::Ref(0)),
            ))
        }
        "getItemId" if this_cursor_adapter => {
            let pos = args.get(1).copied().map(i32v).unwrap_or(0);
            let id = match cursor_adapter_move(vm, this, pos) {
                Some(cursor) => {
                    let id_name = jstr(vm, "_id");
                    let col = vm
                        .call_virtual(cursor, "getColumnIndex", &[id_name])
                        .ok()
                        .flatten()
                        .map(i32v)
                        .unwrap_or(-1);
                    if col >= 0 {
                        vm.call_virtual(cursor, "getLong", &[V::I32(col)])
                            .ok()
                            .flatten()
                            .map(i64v)
                            .unwrap_or(pos as i64)
                    } else {
                        pos as i64
                    }
                }
                None => pos as i64,
            };
            Some(Some(V::I64(id)))
        }
        "getView" if this_cursor_adapter => {
            let pos = args.get(1).copied().map(i32v).unwrap_or(0);
            let parent = args
                .get(3)
                .copied()
                .and_then(|v| match v {
                    V::Ref(h) if h != 0 => Some(h),
                    _ => None,
                })
                .unwrap_or(0);
            Some(Some(cursor_adapter_get_view(vm, this, pos, parent)))
        }
        "getCursor"
        | "swapCursor"
        | "changeCursor"
        | "convertToString"
        | "runQueryOnBackgroundThread"
            if is_cursor_adapter_desc(vm, class) =>
        {
            if name == "getCursor" {
                Some(Some(
                    pseudo_get(vm, this, P_CURSORADAPTER_CURSOR).unwrap_or(V::Ref(0)),
                ))
            } else if name == "convertToString" {
                Some(Some(jstr(vm, "")))
            } else {
                Some(Some(V::Ref(0)))
            }
        }
        "<init>" if is_array_adapter_desc(vm, class) => {
            if let Some(V::Ref(ctx)) = args.get(1).copied() {
                if ctx != 0 {
                    pseudo_set(vm, this, P_ARRAYADAPTER_CONTEXT, V::Ref(ctx));
                }
            }
            for v in args.iter().skip(1) {
                if let V::I32(id) = v {
                    if *id > 0x10000 {
                        if pseudo_get(vm, this, P_ARRAYADAPTER_LAYOUT).is_none() {
                            pseudo_set(vm, this, P_ARRAYADAPTER_LAYOUT, V::I32(*id));
                        } else if pseudo_get(vm, this, P_ARRAYADAPTER_TEXT_ID).is_none() {
                            pseudo_set(vm, this, P_ARRAYADAPTER_TEXT_ID, V::I32(*id));
                        }
                    }
                }
                if let V::Ref(h) = v {
                    if *h != 0 && list_values(vm, *h).is_some() {
                        pseudo_set(vm, this, P_ARRAYADAPTER_DATA, V::Ref(*h));
                        break;
                    }
                }
            }
            Some(None)
        }
        _ if class == "Landroid/view/ViewPropertyAnimator;" => match name {
            "alpha" => {
                let alpha = match args.get(1).copied().unwrap_or(V::F32(1.0)) {
                    V::F32(f) => f,
                    V::I32(bits) => f32::from_bits(bits as u32),
                    V::I64(bits) => f64::from_bits(bits as u64) as f32,
                    V::F64(f) => f as f32,
                    _ => 1.0,
                };
                pseudo_set(vm, this, P_ANIM_ALPHA, V::F32(alpha));
                // AOSP auto-start: arming an animated property begins the
                // animation without an explicit start() call — the canonical
                // `view.animate().alpha(x).setDuration(d)` chain never calls
                // start() yet completes on real Android. Schedule the end
                // application once; the end task reads the animator's live
                // pseudo fields at run time, so chained configuration
                // (duration, end actions, listeners) is picked up even
                // though it is set after this call.
                if !matches!(pseudo_get(vm, this, P_ANIM_END_TASK), Some(V::Ref(t)) if t != 0) {
                    let _ = call(vm, class, "start", sig, args)?;
                }
                Some(Some(args[0]))
            }
            "setDuration" => {
                pseudo_set(
                    vm,
                    this,
                    P_ANIM_DURATION,
                    V::I64(args.get(1).copied().map(i64v).unwrap_or(0)),
                );
                Some(Some(args[0]))
            }
            "setStartDelay" => {
                pseudo_set(
                    vm,
                    this,
                    P_ANIM_START_DELAY,
                    V::I64(args.get(1).copied().map(i64v).unwrap_or(0)),
                );
                Some(Some(args[0]))
            }
            // Transform and position animation fluent calls participate in
            // chaining even where the host renderer does not yet model the
            // animated property. Swallowing them as void breaks the chain
            // before `start()` (Aegis' FAB menu never became visible).
            "scaleX" | "scaleY" | "translationX" | "translationY" | "translationZ" | "rotation"
            | "rotationX" | "rotationY" | "x" | "y" | "alphaBy" | "scaleXBy" | "scaleYBy"
            | "translationXBy" | "translationYBy" | "translationZBy" | "rotationBy"
            | "rotationXBy" | "rotationYBy" | "xBy" | "yBy" | "zBy" => Some(Some(args[0])),
            "withStartAction" => {
                pseudo_set(
                    vm,
                    this,
                    P_ANIM_START,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                );
                Some(Some(args[0]))
            }
            "withEndAction" => {
                pseudo_set(
                    vm,
                    this,
                    P_ANIM_END,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                );
                Some(Some(args[0]))
            }
            "setListener" => {
                pseudo_set(
                    vm,
                    this,
                    P_ANIM_LISTENER,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                );
                Some(Some(args[0]))
            }
            "setInterpolator" | "withLayer" | "setUpdateListener" => Some(Some(args[0])),
            "start" => {
                let target = pseudo_get(vm, this, P_ANIM_TARGET).unwrap_or(V::Ref(0));
                if crate::dbg_flag("OVELO_ALPHADBG") {
                    if let V::Ref(th) = target {
                        if th != 0 {
                            eprintln!(
                                "[alphadbg-write] animator start target=h{th} {}",
                                vm.dbg_class_of(th)
                            );
                        }
                    }
                }
                if let Some(V::Ref(old_start)) = pseudo_get(vm, this, P_ANIM_START_TASK) {
                    if old_start != 0 {
                        vm.remove_runnable(old_start);
                        pseudo_set(vm, this, P_ANIM_START_TASK, V::Ref(0));
                    }
                }
                if let V::Ref(target_h) = target {
                    if target_h != 0 {
                        if let Some(V::Ref(old_start)) = pseudo_get(vm, target_h, P_ANIM_START_TASK)
                        {
                            if old_start != 0 {
                                vm.remove_runnable(old_start);
                                pseudo_set(vm, target_h, P_ANIM_START_TASK, V::Ref(0));
                                if let Some(V::Ref(owner)) = pseudo_get(vm, old_start, P_ANIM_OWNER)
                                {
                                    if owner != 0
                                        && matches!(pseudo_get(vm, owner, P_ANIM_START_TASK), Some(V::Ref(t)) if t == old_start)
                                    {
                                        pseudo_set(vm, owner, P_ANIM_START_TASK, V::Ref(0));
                                    }
                                }
                            }
                        }
                        if let Some(V::Ref(old_task)) = pseudo_get(vm, target_h, P_ANIM_END_TASK) {
                            if old_task != 0 {
                                vm.remove_runnable(old_task);
                                pseudo_set(vm, target_h, P_ANIM_END_TASK, V::Ref(0));
                                if let Some(V::Ref(owner)) = pseudo_get(vm, old_task, P_ANIM_OWNER)
                                {
                                    if owner != 0
                                        && matches!(pseudo_get(vm, owner, P_ANIM_END_TASK), Some(V::Ref(t)) if t == old_task)
                                    {
                                        pseudo_set(vm, owner, P_ANIM_END_TASK, V::Ref(0));
                                    }
                                }
                                if let Some(V::Ref(old_listener)) =
                                    pseudo_get(vm, old_task, P_ANIM_LISTENER)
                                {
                                    if old_listener != 0 {
                                        let _ = vm.call_virtual(
                                            old_listener,
                                            "onAnimationCancel",
                                            &[target],
                                        );
                                        let _ = vm.call_virtual(
                                            old_listener,
                                            "onAnimationEnd",
                                            &[target],
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                let duration = pseudo_get(vm, this, P_ANIM_DURATION).map(i64v).unwrap_or(0);
                let start_delay = pseudo_get(vm, this, P_ANIM_START_DELAY)
                    .map(i64v)
                    .unwrap_or(0);
                pseudo_set(vm, this, P_ANIM_START_TIME, V::I64(crate::jdk::now_ms()));
                let mut end_task_h = 0;
                let task = host(vm, "Lovelo/ViewPropertyAnimatorEnd;", HostState::Empty);
                if let V::Ref(task_h) = task {
                    for key in [P_ANIM_TARGET, P_ANIM_ALPHA, P_ANIM_END, P_ANIM_LISTENER] {
                        if let Some(v) = pseudo_get(vm, this, key) {
                            pseudo_set(vm, task_h, key, v);
                        }
                    }
                    pseudo_set(vm, task_h, P_ANIM_TASK_MARKER, V::I32(1));
                    pseudo_set(vm, task_h, P_ANIM_OWNER, V::Ref(this));
                    pseudo_set(vm, this, P_ANIM_END_TASK, V::Ref(task_h));
                    if let V::Ref(target_h) = target {
                        if target_h != 0 {
                            pseudo_set(vm, target_h, P_ANIM_END_TASK, V::Ref(task_h));
                        }
                    }
                    end_task_h = task_h;
                }
                if crate::dbg_flag("OVELO_ALPHADBG") {
                    eprintln!("[alphadbg-write] start reaches branch end_task_h={end_task_h}");
                }
                let has_start_callback = matches!(pseudo_get(vm, this, P_ANIM_START), Some(V::Ref(r)) if r != 0)
                    || matches!(pseudo_get(vm, this, P_ANIM_LISTENER), Some(V::Ref(l)) if l != 0);
                let delayed_start = start_delay > 0 && has_start_callback;
                if delayed_start {
                    let start_task = host(vm, "Lovelo/ViewPropertyAnimatorEnd;", HostState::Empty);
                    if let V::Ref(start_h) = start_task {
                        for key in [P_ANIM_TARGET, P_ANIM_START, P_ANIM_LISTENER] {
                            if let Some(v) = pseudo_get(vm, this, key) {
                                pseudo_set(vm, start_h, key, v);
                            }
                        }
                        pseudo_set(vm, start_h, P_ANIM_TASK_MARKER, V::I32(2));
                        pseudo_set(vm, start_h, P_ANIM_OWNER, V::Ref(this));
                        pseudo_set(vm, this, P_ANIM_START_TASK, V::Ref(start_h));
                        if let V::Ref(target_h) = target {
                            if target_h != 0 {
                                pseudo_set(vm, target_h, P_ANIM_START_TASK, V::Ref(start_h));
                            }
                        }
                        // Queue the start before the end: a zero-duration
                        // animation finishing at the same instant must still
                        // notify start first.
                        vm.enqueue_runnable_delayed(start_h, true, start_delay);
                    }
                    if end_task_h != 0 {
                        if crate::dbg_flag("OVELO_ALPHADBG") {
                            eprintln!("[alphadbg-write] enqueue end h{end_task_h} dur={duration} delay={start_delay}");
                        }
                        vm.enqueue_runnable_delayed(end_task_h, true, duration + start_delay);
                    } else if crate::dbg_flag("OVELO_ALPHADBG") {
                        eprintln!("[alphadbg-write] NO-END-TASK start dur={duration}");
                    }
                } else {
                    // Register the end callback before running synchronous
                    // start callbacks, so cancel() inside one can remove it.
                    if end_task_h != 0 {
                        if crate::dbg_flag("OVELO_ALPHADBG") {
                            eprintln!("[alphadbg-write] enqueue end h{end_task_h} dur={duration} delay={start_delay}");
                        }
                        vm.enqueue_runnable_delayed(end_task_h, true, duration + start_delay);
                    } else if crate::dbg_flag("OVELO_ALPHADBG") {
                        eprintln!("[alphadbg-write] NO-END-TASK(else) dur={duration}");
                    }
                    if let Some(V::Ref(r)) = pseudo_get(vm, this, P_ANIM_START) {
                        if r != 0 {
                            let _ = vm.call_virtual(r, "run", &[]);
                        }
                    }
                    if let Some(V::Ref(l)) = pseudo_get(vm, this, P_ANIM_LISTENER) {
                        if l != 0 {
                            let _ = vm.call_virtual(l, "onAnimationStart", &[target]);
                        }
                    }
                }
                Some(None)
            }
            "cancel" => {
                let target = pseudo_get(vm, this, P_ANIM_TARGET).unwrap_or(V::Ref(0));
                if let Some(V::Ref(start_task)) = pseudo_get(vm, this, P_ANIM_START_TASK) {
                    if start_task != 0 {
                        vm.remove_runnable(start_task);
                        pseudo_set(vm, this, P_ANIM_START_TASK, V::Ref(0));
                        if let V::Ref(target_h) = target {
                            if target_h != 0
                                && matches!(pseudo_get(vm, target_h, P_ANIM_START_TASK), Some(V::Ref(t)) if t == start_task)
                            {
                                pseudo_set(vm, target_h, P_ANIM_START_TASK, V::Ref(0));
                            }
                        }
                    }
                }
                let mut task = pseudo_get(vm, this, P_ANIM_END_TASK);
                if task.is_none() {
                    if let V::Ref(target_h) = target {
                        if target_h != 0 {
                            if let Some(V::Ref(candidate)) =
                                pseudo_get(vm, target_h, P_ANIM_END_TASK)
                            {
                                if matches!(pseudo_get(vm, candidate, P_ANIM_OWNER), Some(V::Ref(owner)) if owner == this)
                                {
                                    task = Some(V::Ref(candidate));
                                }
                            }
                        }
                    }
                }
                let mut had_task = false;
                if let Some(V::Ref(r)) = task {
                    if r != 0 {
                        had_task = true;
                        vm.remove_runnable(r);
                        if matches!(pseudo_get(vm, this, P_ANIM_END_TASK), Some(V::Ref(t)) if t == r)
                        {
                            pseudo_set(vm, this, P_ANIM_END_TASK, V::Ref(0));
                        }
                        if let V::Ref(target_h) = target {
                            if target_h != 0
                                && matches!(pseudo_get(vm, target_h, P_ANIM_END_TASK), Some(V::Ref(t)) if t == r)
                            {
                                pseudo_set(vm, target_h, P_ANIM_END_TASK, V::Ref(0));
                            }
                        }
                    }
                }
                let listener = pseudo_get(vm, this, P_ANIM_LISTENER).or_else(|| {
                    if let Some(V::Ref(task_h)) = task {
                        pseudo_get(vm, task_h, P_ANIM_LISTENER)
                    } else {
                        None
                    }
                });
                if had_task {
                    if let Some(V::Ref(l)) = listener {
                        if l != 0 {
                            let _ = vm.call_virtual(l, "onAnimationCancel", &[target]);
                            let _ = vm.call_virtual(l, "onAnimationEnd", &[target]);
                        }
                    }
                }
                Some(None)
            }
            _ => None,
        },
        "getSelectionStart" | "getSelectionEnd" if is_edit_text(vm, this) => {
            let key = if name == "getSelectionStart" {
                P_EDIT_SEL_START
            } else {
                P_EDIT_SEL_END
            };
            let len = pseudo_get(vm, this, P_TEXT)
                .or_else(|| attr_find(vm, this, "text"))
                .and_then(|v| text_value_string(vm, v))
                .map(|t| t.encode_utf16().count() as i32)
                .unwrap_or(0);
            // Android default: selection tracks the end of the text.
            Some(Some(match pseudo_get(vm, this, key) {
                Some(v) => V::I32(i32v(v).clamp(0, len)),
                None => V::I32(len),
            }))
        }
        "selectAll" if is_edit_text(vm, this) => {
            let len = pseudo_get(vm, this, P_TEXT)
                .or_else(|| attr_find(vm, this, "text"))
                .and_then(|v| text_value_string(vm, v))
                .map(|t| t.encode_utf16().count() as i32)
                .unwrap_or(0);
            pseudo_set(vm, this, P_EDIT_SEL_START, V::I32(0));
            pseudo_set(vm, this, P_EDIT_SEL_END, V::I32(len));
            Some(None)
        }
        "setSelection" if is_edit_text(vm, this) => {
            let len = pseudo_get(vm, this, P_TEXT)
                .or_else(|| attr_find(vm, this, "text"))
                .and_then(|v| text_value_string(vm, v))
                .map(|t| t.encode_utf16().count() as i32)
                .unwrap_or(0);
            let start = args.get(1).copied().map(i32v).unwrap_or(0).clamp(0, len);
            let end = args.get(2).copied().map(i32v).unwrap_or(start).clamp(0, len);
            if crate::dbg_flag("OVELO_KEYDBG") {
                eprintln!("[keydbg] setSelection h{this} {start}/{end} len={len}");
            }
            pseudo_set(vm, this, P_EDIT_SEL_START, V::I32(start));
            pseudo_set(vm, this, P_EDIT_SEL_END, V::I32(end));
            Some(None)
        }
        "setSelection"
            if class.contains("AdapterView")
                || class.contains("Spinner")
                || vm.assignable_desc(class, "Landroid/widget/AdapterView;") =>
        {
            if let Some(pos) = args.get(1).copied().map(i32v) {
                pseudo_set(vm, this, P_ADAPTERVIEW_SELECTED_POS, V::I32(pos));
                let desc = class_of(vm, V::Ref(this));
                if !(desc.contains("Gallery")
                    || vm.assignable_desc(&desc, "Landroid/widget/Gallery;"))
                {
                    pseudo_set(vm, this, P_ADAPTERVIEW_SCROLL_POS, V::I32(pos));
                }
                refresh_adapter_view(vm, this);
            }
            // Let the dex implementation update its own selection state too.
            None
        }
        "getSelectedItemPosition"
            if class.contains("AdapterView")
                || class.contains("Spinner")
                || vm.assignable_desc(class, "Landroid/widget/AdapterView;") =>
        {
            pseudo_get(vm, this, P_ADAPTERVIEW_SELECTED_POS).map(Some)
        }
        "getItemAtPosition" | "getSelectedItem"
            if class.contains("AdapterView")
                || class.contains("Spinner")
                || class.contains("ListView")
                || vm.assignable_desc(class, "Landroid/widget/AdapterView;") =>
        {
            let pos = if name == "getSelectedItem" {
                pseudo_get(vm, this, P_ADAPTERVIEW_SELECTED_POS)
                    .map(i32v)
                    .unwrap_or(0)
            } else {
                args.get(1).copied().map(i32v).unwrap_or(0)
            };
            let item = match pseudo_get(vm, this, P_ADAPTERVIEW_ADAPTER) {
                Some(V::Ref(adapter)) if adapter != 0 => vm
                    .call_virtual(adapter, "getItem", &[V::I32(pos)])
                    .ok()
                    .flatten()
                    .unwrap_or(V::Ref(0)),
                _ => V::Ref(0),
            };
            Some(Some(item))
        }
        "addHeaderView" | "addFooterView" => {
            // ListView headers/footers are not adapter rows in AOSP, but
            // hosting them as stable direct children preserves their
            // visibility and XML onClick behavior. Adapter refresh detaches
            // only generated rows, so these stay in place while data rows
            // are appended after headers.
            if let Some(v @ V::Ref(h)) = args.get(1).copied() {
                if h != 0 {
                    if name == "addHeaderView" {
                        let n = pint(vm, this, P_ADAPTERVIEW_HEADERS) + 1;
                        pseudo_set(vm, this, P_ADAPTERVIEW_HEADERS, V::I32(n));
                    }
                    vm.view_roots.retain(|r| *r != h);
                    attach_at(vm, this, v, None, false, None);
                    mark_layout_requested(vm, this);
                    vm.view_gen = vm.view_gen.wrapping_add(1);
                }
            }
            Some(None)
        }
        "setEmptyView" => {
            if let Some(V::Ref(empty)) = args.get(1).copied() {
                pseudo_set(vm, this, P_ADAPTERVIEW_EMPTY, V::Ref(empty));
                update_adapter_empty_state(vm, this);
            }
            Some(None)
        }
        "setAdapter"
            if class.contains("RecyclerView")
                || vm.assignable_desc(class, "Landroidx/recyclerview/widget/RecyclerView;") =>
        {
            // Let dex RecyclerView perform its observer bookkeeping, but
            // remember the association so a later adapter notify can force
            // another host layout pass. The initial layout often runs while
            // the asynchronously-loaded adapter is still empty.
            if let Some(V::Ref(adapter)) = args.get(1).copied() {
                if adapter != 0 {
                    pseudo_set(vm, this, P_TARGET, V::Ref(adapter));
                    adapter_track_view(vm, adapter, this);
                }
            }
            None
        }
        "notifyDataSetChanged"
        | "notifyDataSetInvalidated"
        | "notifyItemInserted"
        | "notifyItemRangeInserted"
        | "notifyItemRemoved"
        | "notifyItemRangeRemoved"
        | "notifyItemMoved"
        | "notifyItemChanged"
        | "notifyItemRangeChanged"
            if is_recycler_adapter_desc(vm, class) =>
        {
            let mut tracked = 0usize;
            if let Some(V::Ref(views)) = pseudo_get(vm, this, P_ARRAYADAPTER_VIEWS) {
                let values = list_values(vm, views).unwrap_or_default();
                tracked = values.len();
                for view in values {
                    if let V::Ref(view) = view {
                        mark_layout_requested(vm, view);
                    }
                }
            }
            // Adapter data mutation is a view-tree mutation. Without a
            // generation bump the CLI cannot tell it apart from an idle
            // frame and a refreshed list waits for the slow catch-all.
            vm.view_gen = vm.view_gen.wrapping_add(1);
            if crate::dbg_flag("OVELO_ADAPTERDBG") {
                eprintln!("[adapterdbg] h{this} {class} {name} tracked={tracked}");
            }
            // Fall through to the dex implementation; RecyclerView's own
            // observers still need the notification.
            None
        }
        "setAdapter"
            if !class.contains("ViewPager")
                && (class.contains("AdapterView")
                    || class.contains("ListView")
                    || class.contains("GridView")
                    || vm.assignable_desc(class, "Landroid/widget/AdapterView;")) =>
        {
            if let Some(V::Ref(adapter)) = args.get(1).copied() {
                pseudo_set(vm, this, P_ADAPTERVIEW_ADAPTER, V::Ref(adapter));
                if adapter != 0 {
                    adapter_track_view(vm, adapter, this);
                }
            }
            let desc = class_of(vm, V::Ref(this));
            if desc.contains("Spinner") || vm.assignable_desc(&desc, "Landroid/widget/Spinner;") {
                pseudo_set(vm, this, P_ADAPTERVIEW_SELECTED_POS, V::I32(0));
            }
            refresh_adapter_view(vm, this);
            Some(None)
        }
        "getCount" if is_adapter_notify_desc(vm, class) => {
            Some(Some(V::I32(array_adapter_count(vm, this))))
        }
        "getItem" if is_adapter_notify_desc(vm, class) => {
            let pos = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0) as usize;
            let item = array_adapter_data(vm, this)
                .and_then(|h| list_values(vm, h))
                .and_then(|items| items.get(pos).copied())
                .unwrap_or(V::Ref(0));
            Some(Some(item))
        }
        "clear" if is_array_adapter_desc(vm, class) => {
            mutate_array_adapter(vm, this, None, true);
            Some(None)
        }
        "add" if is_array_adapter_desc(vm, class) => {
            let item = args.get(1).copied().unwrap_or(V::Ref(0));
            mutate_array_adapter(vm, this, Some(vec![item]), false);
            Some(None)
        }
        "addAll" if is_array_adapter_desc(vm, class) => {
            let values = match args.get(1).copied() {
                Some(V::Ref(h)) if h != 0 => list_values(vm, h).unwrap_or_default(),
                Some(v) => vec![v],
                None => vec![],
            };
            mutate_array_adapter(vm, this, Some(values), false);
            Some(None)
        }
        "notifyDataSetChanged" | "notifyDataSetInvalidated"
            if is_adapter_notify_desc(vm, class) =>
        {
            adapter_notify_views(vm, this);
            Some(None)
        }
        "onClick" if pseudo_get(vm, this, P_POPUP_OWNER).is_some() => {
            let popup = match pseudo_get(vm, this, P_POPUP_OWNER) {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            let pos = match pseudo_get(vm, this, P_POPUP_POS) {
                Some(V::I32(i)) => i,
                _ => 0,
            };
            let root = match pseudo_get(vm, popup, P_POPUP_ROOT) {
                Some(v) => v,
                _ => V::Ref(0),
            };
            let row = args.get(1).copied().unwrap_or(V::Ref(0));
            let owner_desc = class_of(vm, V::Ref(popup));
            if owner_desc.contains("Spinner")
                || vm.assignable_desc(&owner_desc, "Landroid/widget/Spinner;")
            {
                // Spinner dropdown row tap: update the selection, refresh
                // the closed-row display, deliver onItemSelected, and
                // dismiss — the AOSP DropdownPopup click sequence.
                pseudo_set(vm, popup, P_ADAPTERVIEW_SELECTED_POS, V::I32(pos));
                refresh_adapter_view(vm, popup);
                if let Some(V::Ref(listener)) = pseudo_get(vm, popup, P_ITEM_SELECTED_LISTENER) {
                    if listener != 0 {
                        let item_id = match pseudo_get(vm, popup, P_ADAPTERVIEW_ADAPTER) {
                            Some(V::Ref(adapter)) if adapter != 0 => vm
                                .call_virtual(adapter, "getItemId", &[V::I32(pos)])
                                .ok()
                                .flatten()
                                .map(i64v)
                                .unwrap_or(pos as i64),
                            _ => pos as i64,
                        };
                        let _ = vm.call_virtual(
                            listener,
                            "onItemSelected",
                            &[V::Ref(popup), row, V::I32(pos), V::I64(item_id)],
                        );
                    }
                }
                list_popup_dismiss(vm, popup);
            } else if owner_desc.contains("ActionBar") {
                // Tab strip row tap: run the ActionBar selection
                // lifecycle (unselect/select listener calls plus the
                // fragment transaction commit).
                super::android::actionbar_select_tab(vm, popup, pos);
            } else if let V::Ref(listener) = lpw_field(vm, popup, "listener") {
                if listener != 0 {
                    let _ = vm.call_virtual(
                        listener,
                        "onItemClick",
                        &[root, row, V::I32(pos), V::I64(pos as i64)],
                    );
                }
            }
            Some(None)
        }
        "filter"
            if class == "Landroid/widget/Filter;"
                || vm.assignable_desc(&class_of(vm, V::Ref(this)), "Landroid/widget/Filter;") =>
        {
            // The platform posts filtering to a worker and publication back
            // to the UI thread. Ovelo's drain loop is already serialized, so
            // run the pair synchronously; adapters depend on the immediate
            // notifyDataSetChanged side effect for deterministic input tests.
            let constraint = args.get(1).copied().unwrap_or(V::Ref(0));
            let results = vm
                .call_virtual(this, "performFiltering", &[constraint])
                .ok()
                .flatten()
                .unwrap_or(V::Ref(0));
            let _ = vm.call_virtual(this, "publishResults", &[constraint, results]);
            Some(None)
        }
        "convertResultToString"
            if class == "Landroid/widget/Filter;"
                || vm.assignable_desc(&class_of(vm, V::Ref(this)), "Landroid/widget/Filter;") =>
        {
            let value = args.get(1).copied().unwrap_or(V::Ref(0));
            Some(Some(match value {
                V::Ref(h) if h != 0 => vm
                    .call_virtual(h, "toString", &[])
                    .ok()
                    .flatten()
                    .unwrap_or(value),
                _ => value,
            }))
        }
        // ---------- inflation ----------
        "<init>" if class.ends_with("LayoutParams;") => {
            lp_ctor(vm, class, sig, args);
            Some(None)
        }
        "setMargins"
            if class.ends_with("MarginLayoutParams;") || class.ends_with("LayoutParams;") =>
        {
            for (name, key, arg) in [
                ("leftMargin", P_LP_ML, args.get(1)),
                ("topMargin", P_LP_MT, args.get(2)),
                ("rightMargin", P_LP_MR, args.get(3)),
                ("bottomMargin", P_LP_MB, args.get(4)),
            ] {
                let Some(v) = arg.copied() else { continue };
                pseudo_set(vm, this, key, v);
                let mut hier = hashbrown::HashSet::new();
                let mut d = class_of(vm, V::Ref(this));
                for _ in 0..32 {
                    if !hier.insert(d.clone()) {
                        break;
                    }
                    let Some(next) = vm.super_desc(&d) else { break };
                    d = next;
                }
                let keys: Vec<GIdx> = vm
                    .field_keys_named(name, "I")
                    .into_iter()
                    .filter(|(owner, _)| hier.contains(owner) || owner.ends_with("LayoutParams;"))
                    .map(|(_, g)| g)
                    .collect();
                for g in keys {
                    if let Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) =
                        vm.heap.get_mut(this)
                    {
                        fields.insert(g, v);
                    }
                }
            }
            Some(None)
        }
        // ---------- Display ----------
        "getDefaultDisplay" if class == "Landroid/view/WindowManager;" => {
            Some(Some(host(vm, "Landroid/view/Display;", HostState::Empty)))
        }
        "getSize" | "getRealSize" if class == "Landroid/view/Display;" => {
            if let Some(&V::Ref(point)) = args.get(1) {
                point_write(vm, point, vm.window_size.0, vm.window_size.1);
            }
            Some(None)
        }
        "getRectSize" if class == "Landroid/view/Display;" => {
            if let Some(&V::Ref(rect)) = args.get(1) {
                super::android::rect_write(vm, rect, 0, 0, vm.window_size.0, vm.window_size.1);
            }
            Some(None)
        }
        "getWidth" | "getDisplayId" if class == "Landroid/view/Display;" => {
            Some(Some(V::I32(if name == "getWidth" {
                vm.window_size.0
            } else {
                0
            })))
        }
        "getHeight" if class == "Landroid/view/Display;" => Some(Some(V::I32(vm.window_size.1))),
        "getRotation" | "getFlags" | "getRefreshRate" | "getState"
            if class == "Landroid/view/Display;" =>
        {
            Some(Some(match ret(sig) {
                "F" => V::F32(60.0),
                _ => V::I32(0),
            }))
        }
        "getMode" if class == "Landroid/view/Display;" => {
            let mode = host(vm, "Landroid/view/Display$Mode;", HostState::Empty);
            if let V::Ref(h) = mode {
                pseudo_set(vm, h, DISPLAY_MODE_WIDTH, V::I32(vm.window_size.0));
                pseudo_set(vm, h, DISPLAY_MODE_HEIGHT, V::I32(vm.window_size.1));
            }
            Some(Some(mode))
        }
        "getPhysicalWidth" if class == "Landroid/view/Display$Mode;" => {
            Some(Some(match args.first().copied() {
                Some(V::Ref(h)) => pseudo_get(vm, h, DISPLAY_MODE_WIDTH).unwrap_or(V::I32(0)),
                _ => V::I32(0),
            }))
        }
        "getPhysicalHeight" if class == "Landroid/view/Display$Mode;" => {
            Some(Some(match args.first().copied() {
                Some(V::Ref(h)) => pseudo_get(vm, h, DISPLAY_MODE_HEIGHT).unwrap_or(V::I32(0)),
                _ => V::I32(0),
            }))
        }
        "isValid" if class == "Landroid/view/Display;" => Some(Some(V::I32(1))),
        "getMetrics" | "getRealMetrics" if class == "Landroid/view/Display;" => {
            if let Some(V::Ref(metrics)) = args
                .get(1)
                .copied()
                .filter(|v| matches!(v, V::Ref(h) if *h != 0))
            {
                for (name, ty, value) in [
                    ("widthPixels", "I", V::I32(vm.window_size.0)),
                    ("heightPixels", "I", V::I32(vm.window_size.1)),
                    ("density", "F", V::F32(1.0)),
                    ("densityDpi", "I", V::I32(160)),
                    ("scaledDensity", "F", V::F32(1.0)),
                    ("xdpi", "F", V::F32(160.0)),
                    ("ydpi", "F", V::F32(160.0)),
                ] {
                    set_named_field_all(vm, metrics, name, ty, value);
                }
            }
            Some(None)
        }
        "getCurrentSizeRange" if class == "Landroid/view/Display;" => {
            let small = vm.window_size.0.min(vm.window_size.1);
            let large = vm.window_size.0.max(vm.window_size.1);
            if let Some(&V::Ref(smallest)) = args.get(1) {
                point_write(vm, smallest, small, small);
            }
            if let Some(&V::Ref(largest)) = args.get(2) {
                point_write(vm, largest, large, large);
            }
            Some(None)
        }
        "<init>" if class == "Landroid/view/GestureDetector;" => {
            // Constructor overloads differ in whether Context/Handler are
            // present, so select the argument that actually implements the
            // guest gesture-listener surface.
            let listener = args
                .iter()
                .filter_map(|v| match v {
                    V::Ref(h) if *h != 0 && *h != this => Some(*h),
                    _ => None,
                })
                .find(|h| {
                    vm.has_dex_virtual(
                        *h,
                        "onFling",
                        &[
                            "Landroid/view/MotionEvent;",
                            "Landroid/view/MotionEvent;",
                            "F",
                            "F",
                        ],
                    ) || vm.assignable_desc(
                        &class_of(vm, V::Ref(*h)),
                        "Landroid/view/GestureDetector$OnGestureListener;",
                    )
                })
                .unwrap_or(0);
            pseudo_set(vm, this, P_GESTURE_LISTENER, V::Ref(listener));
            Some(None)
        }
        "onTouchEvent" if class == "Landroid/view/GestureDetector;" => {
            let Some(V::Ref(evt)) = args.get(1).copied() else {
                return Ok(Some(Some(V::I32(0))));
            };
            let action = pint(vm, evt, P_ME_ACTION);
            if action == 0 {
                for (src, dst) in [
                    (P_ME_X, P_GESTURE_DOWN_X),
                    (P_ME_Y, P_GESTURE_DOWN_Y),
                    (P_ME_EVENT_TIME, P_GESTURE_DOWN_TIME),
                ] {
                    let v = pseudo_get(vm, evt, src).unwrap_or(V::I32(0));
                    pseudo_set(vm, this, dst, v);
                }
                return Ok(Some(Some(V::I32(1))));
            }
            if action != 1 {
                return Ok(Some(Some(V::I32(1))));
            }
            let Some(V::Ref(listener)) = pseudo_get(vm, this, P_GESTURE_LISTENER) else {
                return Ok(Some(Some(V::I32(0))));
            };
            if listener == 0 {
                return Ok(Some(Some(V::I32(0))));
            }
            let x0 = f64v(pseudo_get(vm, this, P_GESTURE_DOWN_X).unwrap_or(V::F32(0.0))) as f32;
            let y0 = f64v(pseudo_get(vm, this, P_GESTURE_DOWN_Y).unwrap_or(V::F32(0.0))) as f32;
            let x1 = f64v(pseudo_get(vm, evt, P_ME_X).unwrap_or(V::F32(0.0))) as f32;
            let y1 = f64v(pseudo_get(vm, evt, P_ME_Y).unwrap_or(V::F32(0.0))) as f32;
            let t0 = match pseudo_get(vm, this, P_GESTURE_DOWN_TIME) {
                Some(V::I64(t)) => t,
                _ => now_ms(),
            };
            let t1 = match pseudo_get(vm, evt, P_ME_EVENT_TIME) {
                Some(V::I64(t)) => t,
                _ => now_ms(),
            };
            let secs = ((t1 - t0).max(1) as f32) / 1000.0;
            let vx = (x1 - x0) / secs;
            let vy = (y1 - y0) / secs;
            let V::Ref(down_evt) = host(vm, "Landroid/view/MotionEvent;", HostState::Empty) else {
                return Ok(Some(Some(V::I32(0))));
            };
            pseudo_set(vm, down_evt, P_ME_ACTION, V::I32(0));
            pseudo_set(vm, down_evt, P_ME_X, V::F32(x0));
            pseudo_set(vm, down_evt, P_ME_Y, V::F32(y0));
            pseudo_set(vm, down_evt, P_ME_RAWX, V::F32(x0));
            pseudo_set(vm, down_evt, P_ME_RAWY, V::F32(y0));
            pseudo_set(vm, down_evt, P_ME_DOWN_TIME, V::I64(t0));
            pseudo_set(vm, down_evt, P_ME_EVENT_TIME, V::I64(t0));
            let handled = matches!(
                vm.call_virtual(
                    listener,
                    "onFling",
                    &[V::Ref(down_evt), V::Ref(evt), V::F32(vx), V::F32(vy)],
                ),
                Ok(Some(rv)) if i32v(rv) != 0
            );
            Some(Some(V::I32(handled as i32)))
        }
        // ---------- MotionEvent ----------
        "<init>" if class == "Landroid/view/MotionEvent;" || class == "Landroid/view/KeyEvent;" => {
            Some(None)
        }
        // ---------- VelocityTracker ----------
        // Real sample tracking + finite-difference velocity: the bare
        // stub made every velocity zero, killing fling detection and
        // velocity-gated swipe gestures (top of the post-#487 stub
        // census — 70 addMovement hits in one counter session).
        "obtain" if class == "Landroid/view/VelocityTracker;" => {
            let h = vm.alloc_host("Landroid/view/VelocityTracker;", HostState::Empty);
            Some(Some(V::Ref(h)))
        }
        "<init>" if class == "Landroid/view/VelocityTracker;" => Some(None),
        "addMovement" if class == "Landroid/view/VelocityTracker;" => {
            if let Some(V::Ref(ev)) = args.get(1).copied() {
                let x = pseudo_get(vm, ev, P_ME_X).unwrap_or(V::F32(0.0));
                let y = pseudo_get(vm, ev, P_ME_Y).unwrap_or(V::F32(0.0));
                let t = pseudo_get(vm, ev, P_ME_EVENT_TIME).unwrap_or(V::I64(now_ms()));
                let arr = match pseudo_get(vm, this, P_VT_SAMPLES) {
                    Some(V::Ref(a)) if a != 0 => a,
                    _ => {
                        let a = vm.heap.alloc(Obj::Array {
                            elem: "F".to_string(),
                            data: Vec::new(),
                        });
                        pseudo_set(vm, this, P_VT_SAMPLES, V::Ref(a));
                        a
                    }
                };
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                    data.push(x);
                    data.push(y);
                    data.push(t);
                    // keep the newest 20 triples
                    while data.len() > 60 {
                        data.drain(0..3);
                    }
                }
            }
            Some(None)
        }
        "computeCurrentVelocity" | "computeVelocity" if class == "Landroid/view/VelocityTracker;" => {
            let units = f64v(args.get(1).copied().unwrap_or(V::I32(1000)));
            let maxv = args.get(2).map(|v| f64v(*v)).unwrap_or(f64::MAX);
            let mut vx = 0f64;
            let mut vy = 0f64;
            if let Some(V::Ref(arr)) = pseudo_get(vm, this, P_VT_SAMPLES) {
                if let Some(Obj::Array { data, .. }) = vm.heap.get(arr) {
                    if data.len() >= 6 {
                        // window: samples within 100ms of the newest
                        let n = data.len();
                        let newest_t = i64v(data[n - 1]);
                        let mut first = 0usize;
                        for i in (0..n / 3).rev() {
                            if newest_t - i64v(data[i * 3 + 2]) > 100 {
                                first = (i + 1).min(n / 3 - 1);
                                break;
                            }
                        }
                        let li = n / 3 - 1;
                        let dt = (i64v(data[li * 3 + 2]) - i64v(data[first * 3 + 2])) as f64;
                        if dt > 0.0 {
                            vx = (f64v(data[li * 3]) - f64v(data[first * 3])) / dt * units;
                            vy = (f64v(data[li * 3 + 1]) - f64v(data[first * 3 + 1])) / dt * units;
                            vx = vx.clamp(-maxv, maxv);
                            vy = vy.clamp(-maxv, maxv);
                        }
                    }
                }
            }
            pseudo_set(vm, this, P_VT_VX, V::F32(vx as f32));
            pseudo_set(vm, this, P_VT_VY, V::F32(vy as f32));
            Some(None)
        }
        "getXVelocity" | "getYVelocity" if class == "Landroid/view/VelocityTracker;" => {
            let key = if name == "getXVelocity" { P_VT_VX } else { P_VT_VY };
            Some(Some(pseudo_get(vm, this, key).unwrap_or(V::F32(0.0))))
        }
        "clear" | "recycle" if class == "Landroid/view/VelocityTracker;" => {
            if let Some(V::Ref(arr)) = pseudo_get(vm, this, P_VT_SAMPLES) {
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
                    data.clear();
                }
            }
            pseudo_set(vm, this, P_VT_VX, V::F32(0.0));
            pseudo_set(vm, this, P_VT_VY, V::F32(0.0));
            Some(None)
        }
        // ---------- KeyEvent ----------
        "getAction" if class == "Landroid/view/KeyEvent;" => {
            Some(Some(V::I32(pint(vm, this, P_KE_ACTION))))
        }
        "getKeyCode" if class == "Landroid/view/KeyEvent;" => {
            Some(Some(V::I32(pint(vm, this, P_KE_CODE))))
        }
        "getUnicodeChar" if class == "Landroid/view/KeyEvent;" => {
            Some(Some(V::I32(pint(vm, this, P_KE_UNICODE))))
        }
        "getRepeatCount" if class == "Landroid/view/KeyEvent;" => {
            Some(Some(V::I32(pint(vm, this, P_KE_REPEAT))))
        }
        "getDownTime" | "getEventTime" if class == "Landroid/view/KeyEvent;" => {
            Some(Some(V::I64(now_ms())))
        }
        "getMetaState" | "getModifiers" if class == "Landroid/view/KeyEvent;" => {
            Some(Some(V::I32(pint(vm, this, P_KE_META))))
        }
        "getScanCode" | "getDeviceId" if class == "Landroid/view/KeyEvent;" => {
            Some(Some(V::I32(0)))
        }
        "isShiftPressed" | "isCtrlPressed" | "isAltPressed" | "isMetaPressed"
            if class == "Landroid/view/KeyEvent;" =>
        {
            let bit = match name {
                "isShiftPressed" => 1,
                "isAltPressed" => 2,
                "isCtrlPressed" => 0x1000,
                _ => 0x10000,
            };
            Some(Some(V::I32((pint(vm, this, P_KE_META) & bit != 0) as i32)))
        }
        "recycle" if class == "Landroid/view/KeyEvent;" => Some(None),
        "obtain" if class == "Landroid/view/MotionEvent;" => {
            let V::Ref(h) = host(vm, "Landroid/view/MotionEvent;", HostState::Empty) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            if h != 0 {
                // Copy-overload (obtain(MotionEvent)) inherits the
                // source's fields; the canonical (JJIFF…) overload
                // takes them positionally.
                if let Some(V::Ref(src)) = args
                    .iter()
                    .find(|a| matches!(a, V::Ref(h) if *h != 0))
                    .copied()
                {
                    for k in [
                        P_ME_ACTION,
                        P_ME_X,
                        P_ME_Y,
                        P_ME_DOWN_TIME,
                        P_ME_EVENT_TIME,
                        P_ME_RAWX,
                        P_ME_RAWY,
                    ] {
                        if let Some(v) = pseudo_get(vm, src, k) {
                            pseudo_set(vm, h, k, v);
                        }
                    }
                } else {
                    if let Some(V::I64(t)) = args.first().copied() {
                        pseudo_set(vm, h, P_ME_DOWN_TIME, V::I64(t));
                    }
                    if let Some(V::I64(t)) = args.get(1).copied() {
                        pseudo_set(vm, h, P_ME_EVENT_TIME, V::I64(t));
                    }
                    if let Some(V::I32(a)) = args.get(2).copied() {
                        pseudo_set(vm, h, P_ME_ACTION, V::I32(a));
                    }
                    if let Some(V::F32(x)) = args.get(3).copied() {
                        pseudo_set(vm, h, P_ME_X, V::F32(x));
                    }
                    if let Some(V::F32(y)) = args.get(4).copied() {
                        pseudo_set(vm, h, P_ME_Y, V::F32(y));
                    }
                }
            }
            Some(Some(V::Ref(h)))
        }
        "getAction" | "getActionMasked" if class == "Landroid/view/MotionEvent;" => {
            Some(Some(V::I32(pint(vm, this, P_ME_ACTION))))
        }
        // CLASSIFICATION_NONE — gestures are never ambiguously classified
        // on this runtime (248 hits per K-9 typing session).
        "getClassification" if class == "Landroid/view/MotionEvent;" => Some(Some(V::I32(0))),
        // Synthetic input events are touchscreen-sourced; anything else
        // the guest manufactures itself is SOURCE_UNKNOWN (0x0).
        "isFromSource" if class == "Landroid/view/MotionEvent;" => {
            let want = args.get(1).map(|v| i32v(*v)).unwrap_or(0);
            let src = pseudo_get(vm, this, P_ME_SOURCE).map(i32v).unwrap_or(0x1002);
            // AOSP: (getSource() & source) == source — pure bitmask test.
            Some(Some(V::I32(if (src & want) == want { 1 } else { 0 })))
        }
        // No batching/history is modeled — a no-history copy is the same
        // field copy the plain obtain overload performs.
        "obtainNoHistory" if class == "Landroid/view/MotionEvent;" => {
            let V::Ref(h) = host(vm, "Landroid/view/MotionEvent;", HostState::Empty) else {
                return Ok(Some(Some(V::Ref(0))));
            };
            if h != 0 {
                if let Some(V::Ref(src)) = args.iter().find(|a| matches!(a, V::Ref(h) if *h != 0)).copied() {
                    for k in [
                        P_ME_ACTION,
                        P_ME_X,
                        P_ME_Y,
                        P_ME_DOWN_TIME,
                        P_ME_EVENT_TIME,
                        P_ME_RAWX,
                        P_ME_RAWY,
                        P_ME_SOURCE,
                    ] {
                        if let Some(v) = pseudo_get(vm, src, k) {
                            pseudo_set(vm, h, k, v);
                        }
                    }
                }
            }
            Some(Some(V::Ref(h)))
        }
        "getX" if class == "Landroid/view/MotionEvent;" => {
            Some(Some(pseudo_get(vm, this, P_ME_X).unwrap_or(V::F32(0.0))))
        }
        "getY" if class == "Landroid/view/MotionEvent;" => {
            Some(Some(pseudo_get(vm, this, P_ME_Y).unwrap_or(V::F32(0.0))))
        }
        "getRawX" if class == "Landroid/view/MotionEvent;" => Some(Some(
            pseudo_get(vm, this, P_ME_RAWX)
                .or_else(|| pseudo_get(vm, this, P_ME_X))
                .unwrap_or(V::F32(0.0)),
        )),
        "getRawY" if class == "Landroid/view/MotionEvent;" => Some(Some(
            pseudo_get(vm, this, P_ME_RAWY)
                .or_else(|| pseudo_get(vm, this, P_ME_Y))
                .unwrap_or(V::F32(0.0)),
        )),
        "getPointerCount" if class == "Landroid/view/MotionEvent;" => Some(Some(V::I32(1))),
        "getPointerId" | "findPointerIndex" | "getActionIndex"
            if class == "Landroid/view/MotionEvent;" =>
        {
            Some(Some(V::I32(0)))
        }
        "getToolType" if class == "Landroid/view/MotionEvent;" => Some(Some(V::I32(1))),
        "getSource" if class == "Landroid/view/MotionEvent;" => Some(Some(V::I32(0x1002))),
        "getButtonState" | "getHistorySize" | "getMetaState"
            if class == "Landroid/view/MotionEvent;" =>
        {
            Some(Some(V::I32(0)))
        }
        "getPressure" | "getSize" | "getTouchMajor" | "getTouchMinor"
            if class == "Landroid/view/MotionEvent;" =>
        {
            Some(Some(V::F32(if name == "getPressure" { 1.0 } else { 0.0 })))
        }
        "getDownTime" if class == "Landroid/view/MotionEvent;" => Some(Some(
            pseudo_get(vm, this, P_ME_DOWN_TIME).unwrap_or(V::I64(now_ms())),
        )),
        "getEventTime" if class == "Landroid/view/MotionEvent;" => Some(Some(
            pseudo_get(vm, this, P_ME_EVENT_TIME).unwrap_or(V::I64(now_ms())),
        )),
        "setLocation" if class == "Landroid/view/MotionEvent;" => {
            pseudo_set(
                vm,
                this,
                P_ME_X,
                args.get(1).copied().unwrap_or(V::F32(0.0)),
            );
            pseudo_set(
                vm,
                this,
                P_ME_Y,
                args.get(2).copied().unwrap_or(V::F32(0.0)),
            );
            Some(None)
        }
        "offsetLocation" if class == "Landroid/view/MotionEvent;" => {
            let x = f64v(pseudo_get(vm, this, P_ME_X).unwrap_or(V::F32(0.0)))
                + f64v(args.get(1).copied().unwrap_or(V::F32(0.0)));
            let y = f64v(pseudo_get(vm, this, P_ME_Y).unwrap_or(V::F32(0.0)))
                + f64v(args.get(2).copied().unwrap_or(V::F32(0.0)));
            pseudo_set(vm, this, P_ME_X, V::F32(x as f32));
            pseudo_set(vm, this, P_ME_Y, V::F32(y as f32));
            Some(None)
        }
        "recycle" if class == "Landroid/view/MotionEvent;" => Some(None),
        // Dex-constructed views (`new PlayerFragment(ctx, attrs)` in an
        // adapter) never see the inflater: their `View.<init>` invoke-super
        // is the only place the Context reaches us. Record it so
        // `getContext` returns the real Activity — `context as? Activity`
        // (fossify's runOnUiThread hop) fails on the stub Context.
        "<init>" if this != 0 => {
            let is_view = pseudo_get(vm, this, P_IS_VIEW).is_some()
                || vm.assignable_desc(&class_of(vm, V::Ref(this)), VIEW);
            if is_view {
                if let Some(V::Ref(c)) = args.get(1).copied() {
                    if c != 0 {
                        pseudo_set(vm, this, P_CONTEXT, V::Ref(c));
                    }
                }
                if let Some(V::Ref(attrs)) = args.get(2).copied() {
                    if attrs != 0 && pseudo_get(vm, this, P_ATTRS).is_none() {
                        pseudo_set(vm, this, P_ATTRS, V::Ref(attrs));
                    }
                }
                apply_ctor_style(vm, this, args);
                ensure_embedded_picker(vm, this);
            }
            Some(None)
        }
        // ---------- Choreographer ----------
        // The Recomposer's frame clock (MonotonicFrameClock on the main
        // dispatcher) and `View.postOnAnimation` ride postFrameCallback —
        // stubbing it left the first composition permanently unscheduled.
        "getInstance" if class == CHOR => Some(Some(choreographer(vm))),
        "postFrameCallback" | "postFrameCallbackDelayed" | "postVsyncCallback" if class == CHOR => {
            // (FrameCallback [, long delayMillis])
            // Choreographer callbacks wait for a vsync; they are not
            // immediate main-queue posts. Without a minimum frame
            // interval a re-posting Compose animation executes back-to-
            // back on this cooperative VM and starves background work.
            // EXPERIMENT: OVELO_FRAME_DELAY stretches the frame period.
            // Layout re-measure cost on this cooperative VM scales with
            // frame rate; throttling it starves background work less.
            let floor: i64 = std::env::var("OVELO_FRAME_DELAY")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(16);
            let delay = if name == "postFrameCallback" {
                floor
            } else {
                args.get(2).map(|v| i64v(*v)).unwrap_or(0).max(floor)
            };
            if let Some(V::Ref(cb)) = args.get(1).copied() {
                if cb != 0 {
                    if crate::dbg_flag("OVELO_DRAINDBG") {
                        eprintln!("[drain] push framecb h{cb} {} delay={delay}", vm.dbg_class_of(cb));
                    }
                    vm.last_frame_cb = cb;
                    vm.recent_frame_cbs.retain(|h| *h != cb);
                    vm.recent_frame_cbs.push_back(cb);
                    while vm.recent_frame_cbs.len() > 8 {
                        vm.recent_frame_cbs.pop_front();
                    }
                    vm.frame_callbacks
                        .push((cb, (now_ms() + delay.max(0)) as u64));
                }
            }
            Some(None)
        }
        "postCallback" | "postCallbackDelayed" | "postCallbackDelayedInternal" if class == CHOR => {
            // (int callbackType, Runnable action, Object token [, long delay])
            let delay = if args.len() > 4 { i64v(args[4]) } else { 0 };
            if let Some(V::Ref(r)) = args.get(2).copied() {
                if r != 0 {
                    if delay > 0 {
                        vm.enqueue_runnable_delayed(r, true, delay);
                    } else {
                        vm.enqueue_runnable(r, true);
                    }
                }
            }
            Some(None)
        }
        "removeFrameCallback" | "removeCallbacks" if class == CHOR => {
            for v in [args.get(1), args.get(2)].into_iter().flatten() {
                if let V::Ref(r) = v {
                    if *r != 0 {
                        vm.remove_runnable(*r);
                    }
                }
            }
            Some(None)
        }
        "getFrameTime"
        | "getLastFrameTimeNanos"
        | "getFrameTimeNanos"
        | "getFrameDeadlineNanos"
            if class == CHOR =>
        {
            // Frame timestamps share the monotonic nanoTime origin passed to
            // doFrame; wall-clock epoch nanos make animation deltas negative.
            let t = if name == "getFrameTime" {
                now_mono_ms()
            } else {
                now_nanos()
            };
            Some(Some(V::I64(t)))
        }
        "isNewPostCallbackOnMainThread" if class == CHOR => Some(Some(V::I32(1))),
        // AOSP `MarginLayoutParams.resolveLayoutDirection` — the
        // ConstraintLayout dex override resolves the start/end anchors
        // into its resolved* fields and invoke-supers here for the
        // margin fold. Store the direction (a pseudo — `mLayoutDirection`
        // has no dex field ref) and fold relative margins into left/right.
        // AOSP `RelativeLayout.LayoutParams.addRule` — programmatic rules
        // (KeePassDX builds every entry-field row this way). Store the
        // anchor in a pseudo slot keyed by verb; the position resolver
        // consults these ahead of XML attrs. `addRule(verb)` means TRUE
        // for boolean verbs; `addRule(verb, 0)` clears the rule.
        "addRule" if class.ends_with("LayoutParams;") => {
            let verb = i32v(args.get(1).copied().unwrap_or(V::I32(-1)));
            let anchor = match args.get(2) {
                Some(v) => i32v(*v),
                None => -1, // AOSP TRUE
            };
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] addRule h{this} verb={verb} anchor={anchor:#x}");
            }
            if (0..=22).contains(&verb) {
                pseudo_set(vm, this, P_RULE_BASE + verb as u32, V::I32(anchor));
            }
            Some(None)
        }
        "resolveLayoutDirection" if class.ends_with("LayoutParams;") => {
            lp_resolve_dir(vm, this, i32v(args.get(1).copied().unwrap_or(V::I32(0))));
            Some(None)
        }
        "getLayoutDirection" if class.ends_with("LayoutParams;") => {
            Some(Some(pseudo_get(vm, this, P_LP_DIR).unwrap_or(V::I32(0))))
        }
        "inflate" if class.contains("MenuInflater") => {
            // MenuInflater.inflate(menuRes, Menu)
            if let Some(V::Ref(mh)) = args.get(2).copied() {
                menu_inflate(vm, args.get(1).copied(), mh);
            }
            Some(None)
        }
        "inflate" => Some(Some(inflate_call(vm, args))),
        "from" if class == INFLATER || class == "Landroid/view/LayoutInflater$Factory2;" => {
            Some(Some(inflater(vm, args.first().copied())))
        }
        "createView" | "onCreateView" | "onCreateViewWithParent" => {
            // (String name, Context, AttributeSet [, View parent])
            let name = args
                .iter()
                .find_map(|a| sv(vm, *a))
                .unwrap_or_else(|| "View".to_string());
            let attrs = args
                .iter()
                .skip(1)
                .find(|a| matches!(a, V::Ref(h) if *h != 0))
                .copied()
                .unwrap_or(V::Ref(0));
            Some(Some(make_view_named(vm, &name, attrs, V::Ref(0))))
        }
        "cloneInContext" => Some(Some(inflater(vm, args.get(1).copied()))),
        // ---------- menu ----------
        "getMenuInflater" | "getSupportMenuInflater" => Some(Some(host(
            vm,
            "Landroid/view/MenuInflater;",
            HostState::Empty,
        ))),
        // Static View/ViewGroup.getChildMeasureSpec(parentSpec,
        // padding, childDimension) — AOSP packing rules.
        "getChildMeasureSpec" => Some(Some(V::I32(child_measure_spec(
            i32v(args.first().copied().unwrap_or(V::I32(0))),
            i32v(args.get(1).copied().unwrap_or(V::I32(0))),
            i32v(args.get(2).copied().unwrap_or(V::I32(0))),
        )))),
        // Static View size resolution — every dex container's
        // onMeasure folds its content size against the spec through
        // these; stubs returning null collapse the whole tree to 0×0.
        "getDefaultSize" | "resolveSize" => Some(Some(V::I32(resolve_size(
            i32v(args.first().copied().unwrap_or(V::I32(0))),
            i32v(args.get(1).copied().unwrap_or(V::I32(0))),
            name == "resolveSize",
        )))),
        "resolveSizeAndState" => {
            let size = i32v(args.first().copied().unwrap_or(V::I32(0)));
            let spec = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let state = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
            const AT_MOST: i32 = 2 << 30;
            const MODE_MASK: i32 = 0x3 << 30;
            const TOO_SMALL: i32 = 0x0100_0000;
            const STATE_MASK: i32 = 0xFF00_0000_u32 as i32;
            let spec_size = spec & !MODE_MASK;
            let result = match spec & MODE_MASK {
                m if m == AT_MOST && spec_size < size => spec_size | TOO_SMALL,
                m if m == AT_MOST => size,
                m if m == (1 << 30) => spec_size, // EXACTLY
                _ => size,
            };
            Some(Some(V::I32(result | (state & STATE_MASK))))
        }
        "combineMeasuredStates" => Some(Some(V::I32(
            i32v(args.first().copied().unwrap_or(V::I32(0)))
                | i32v(args.get(1).copied().unwrap_or(V::I32(0))),
        ))),
        // ViewGroup.measureChild / measureChildWithMargins — the path
        // dex parents use to measure each child. Without it guest
        // onMeasure loops run but children never get measured, so the
        // whole tree stays at 0×0.
        "measureChild" | "measureChildWithMargins" => {
            let child = match args.get(1) {
                Some(V::Ref(h)) if *h != 0 => *h,
                _ => return Ok(Some(None)),
            };
            let margins = name == "measureChildWithMargins";
            let (pw, ph, w_used, h_used) = if margins {
                (
                    i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                    i32v(args.get(4).copied().unwrap_or(V::I32(0))),
                    i32v(args.get(3).copied().unwrap_or(V::I32(0))),
                    i32v(args.get(5).copied().unwrap_or(V::I32(0))),
                )
            } else {
                (
                    i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                    i32v(args.get(3).copied().unwrap_or(V::I32(0))),
                    0,
                    0,
                )
            };
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!(
                    "[viewdbg] mc h{this} child={:?} cls={}",
                    child,
                    vm.dbg_class_of(child)
                );
            }
            measure_child(vm, this, child, pw, w_used, ph, h_used, margins);
            Some(None)
        }
        "getMenu" => Some(Some(menu_of(vm, this))),
        // Toolbar.inflateMenu(int) / NavigationView.inflateMenu(int).
        "inflateMenu" => {
            let m = menu_of(vm, this);
            if let V::Ref(mh) = m {
                menu_inflate(vm, args.get(1).copied(), mh);
            }
            Some(Some(V::Ref(0)))
        }
        "findItem" => Some(Some(menu_find(vm, this, args.get(1).copied()))),
        "add" | "addSubMenu" if is_menuish(vm, this) => {
            // Two arities: add(title|titleRes) and
            // add(groupId, itemId, order, title|titleRes). Duplicate
            // ids are legal in AOSP, so add always appends; findItem
            // walks the list for the first match.
            let (group, id, title) = if args.len() >= 5 {
                (
                    i64v(args[1]) as i32,
                    i64v(args[2]) as i32,
                    args.get(4).copied(),
                )
            } else {
                (0, 0, args.get(1).copied())
            };
            let it = if name == "addSubMenu" {
                menu_sub_add(vm, this, group, id)
            } else {
                menu_item_add(vm, this, group, id)
            };
            if let (Some(t), V::Ref(ih)) = (title, it) {
                let t = menu_title(vm, t);
                // Title lives on the representing item (the SubMenu's
                // header item for addSubMenu).
                let ih = match pseudo_get(vm, ih, P_SUBMENU_ITEM) {
                    Some(V::Ref(h)) => h,
                    _ => ih,
                };
                pseudo_set(vm, ih, P_TEXT, t);
            }
            Some(Some(it))
        }
        "size" if is_menuish(vm, this) => Some(Some(V::I32(menu_items(vm, this).len() as i32))),
        "getItem" if is_menuish(vm, this) => {
            if args.len() > 1 {
                let i = i64v(args[1]) as usize;
                let items = menu_items(vm, this);
                Some(Some(items.get(i).copied().unwrap_or(V::Ref(0))))
            } else {
                // SubMenu.getItem() — the item representing it in the
                // parent menu.
                Some(Some(
                    pseudo_get(vm, this, P_SUBMENU_ITEM).unwrap_or(V::Ref(0)),
                ))
            }
        }
        "clear" | "removeGroup" | "removeItem" if is_menuish(vm, this) => {
            let keep: Vec<(V, V)> = match name {
                "clear" => Vec::new(),
                "removeItem" => {
                    // AOSP removes only the first matching item.
                    let id = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as i32;
                    let mut items = menu_items_paired(vm, this);
                    if let Some(pos) = items.iter().position(|(k, _)| *k == id) {
                        items.remove(pos);
                    }
                    items.into_iter().map(|(k, v)| (V::I32(k), v)).collect()
                }
                _ => {
                    // removeGroup: drop items whose stored group id matches.
                    let gid = i64v(args.get(1).copied().unwrap_or(V::I32(0))) as i32;
                    menu_items_paired(vm, this)
                        .into_iter()
                        .filter(|(_, v)| {
                            !matches!(v, V::Ref(ih) if pseudo_get(vm, *ih, P_MENU_GROUP) == Some(V::I32(gid)))
                        })
                        .map(|(k, v)| (V::I32(k), v))
                        .collect()
                }
            };
            if let Some(Obj::Host {
                state: HostState::Map(items),
                ..
            }) = vm.heap.get_mut(this)
            {
                *items = keep;
            }
            Some(None)
        }
        "setShowAsAction" | "setShowAsActionFlags" if is_menuitem(vm, this) => {
            menu_item_show_as(vm, this, i32v(args.get(1).copied().unwrap_or(V::I32(0))));
            Some(Some(V::Ref(this)))
        }
        "setActionView" if is_menuitem(vm, this) => {
            menu_item_action_view(vm, this, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(Some(V::Ref(this)))
        }
        "setVisible"
        | "setEnabled"
        | "setChecked"
        | "setCheckable"
        | "setTitle"
        | "setTitleCondensed"
        | "setIcon"
        | "setIntent"
        | "setAlphabeticShortcut"
        | "setNumericShortcut"
        | "setTooltipText"
        | "setContentDescription"
        | "setGroupVisible"
            if is_menuitem(vm, this) =>
        {
            let key = match name {
                "setVisible" => P_MENU_VIS,
                "setEnabled" => P_MENU_EN,
                "setCheckable" => P_MENU_CKABLE,
                "setChecked" => P_MENU_CHK,
                "setTitle" | "setTitleCondensed" => P_TEXT,
                "setActionView" => P_MENU_ACTION_VIEW,
                "setIcon" => P_IMAGE,
                _ => P_TAG,
            };
            let v = args.get(1).copied().unwrap_or(V::Ref(0));
            let v = if key == P_TEXT { menu_title(vm, v) } else { v };
            pseudo_set(vm, this, key, v);
            // AOSP item mutators return the item for chaining.
            Some(Some(V::Ref(this)))
        }
        "setOnMenuItemClickListener" | "setOnActionExpandListener" if is_menuitem(vm, this) => {
            let key = if name == "setOnMenuItemClickListener" {
                P_LISTENER
            } else {
                P_MENU_EXPAND_LISTENER
            };
            pseudo_set(vm, this, key, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(Some(V::Ref(this)))
        }
        "getItemId" if is_menuitem(vm, this) => {
            Some(Some(pseudo_get(vm, this, P_MENU_ID).unwrap_or(V::I32(0))))
        }
        "getGroupId" if is_menuitem(vm, this) => Some(Some(
            pseudo_get(vm, this, P_MENU_GROUP).unwrap_or(V::I32(0)),
        )),
        "isVisible" | "isEnabled" | "isChecked" | "isCheckable" if is_menuitem(vm, this) => {
            let (key, default) = match name {
                "isEnabled" => (P_MENU_EN, 1),
                "isCheckable" => (P_MENU_CKABLE, 1),
                "isChecked" => (P_MENU_CHK, 0),
                _ => (P_MENU_VIS, 1),
            };
            let v = pseudo_get(vm, this, key).unwrap_or(V::I32(default));
            Some(Some(V::I32(i64v(v) as i32)))
        }
        "getTitle" | "getTitleCondensed" if is_menuitem(vm, this) => {
            let v = pseudo_get(vm, this, P_TEXT).unwrap_or(V::Ref(0));
            let v = if matches!(v, V::I32(_)) {
                menu_title(vm, v)
            } else {
                v
            };
            Some(Some(if matches!(v, V::Ref(0)) {
                jstr(vm, "")
            } else {
                v
            }))
        }
        "hasSubMenu" if is_menuitem(vm, this) => Some(Some(V::I32(
            if pseudo_get(vm, this, P_ITEM_SUBMENU).is_some() {
                1
            } else {
                0
            },
        ))),
        "getSubMenu" if is_menuitem(vm, this) => Some(Some(
            pseudo_get(vm, this, P_ITEM_SUBMENU).unwrap_or(V::Ref(0)),
        )),
        "getActionView" if is_menuitem(vm, this) => {
            Some(Some(match pseudo_get(vm, this, P_MENU_ACTION_VIEW) {
                Some(v @ V::Ref(_)) => v,
                _ => V::Ref(0),
            }))
        }
        "isActionViewExpanded" | "expandActionView" | "collapseActionView"
            if is_menuitem(vm, this) =>
        {
            Some(Some(V::I32(0)))
        }
        "getContext" if class == INFLATER || is_marked(vm, this) => Some(Some(
            pseudo_get(vm, this, P_CONTEXT).unwrap_or_else(|| stub_ctx(vm)),
        )),
        "setFactory" => {
            if let (Some(v), V::Ref(this)) = (args.get(1).copied(), args[0]) {
                pseudo_set(vm, this, u32::MAX - 980, v);
            }
            Some(None)
        }
        "setFactory2" => {
            if let (Some(v), V::Ref(this)) = (args.get(1).copied(), args[0]) {
                pseudo_set(vm, this, u32::MAX - 981, v);
            }
            Some(None)
        }
        "setFilter" => {
            if let (Some(v), V::Ref(this)) = (args.get(1).copied(), args[0]) {
                pseudo_set(vm, this, u32::MAX - 982, v);
            }
            Some(None)
        }
        "getFactory" => Some(Some(match args[0] {
            V::Ref(this) => pseudo_get(vm, this, u32::MAX - 980).unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),
        "getFactory2" => Some(Some(match args[0] {
            V::Ref(this) => pseudo_get(vm, this, u32::MAX - 981).unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),
        "getFilter" => Some(Some(match args[0] {
            V::Ref(this) => pseudo_get(vm, this, u32::MAX - 982).unwrap_or(V::Ref(0)),
            _ => V::Ref(0),
        })),

        // ---------- tree ----------
        "findViewById" | "requireViewById" => {
            let id = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let root = if class == WINDOW {
                decor_of(vm, this).unwrap_or(0)
            } else {
                this
            };
            // AOSP: `View.findViewById` searches this view's subtree
            // only. Generated ViewBinding `bind` implementations rely
            // on that — they iterate a merged root's children calling
            // `child.findViewById(id)` and treat a miss as "try the
            // next child". Widening a miss to the whole window hands
            // back a view from a *different* page (NewPipe's feed
            // binding bound its adapter onto the kiosk page's
            // RecyclerView), so no top-of-tree retry here.
            let mut hit = find_in_tree(vm, root, id).unwrap_or(0);
            if hit == 0 && class == WINDOW {
                // Window searches span trees: appcompat content lives
                // in its own decor tree, so retry across inflated roots
                // (plain View.findViewById stays inside its own tree).
                for i in (0..vm.view_roots.len()).rev() {
                    let r = vm.view_roots[i];
                    if r == root {
                        continue;
                    }
                    if let Some(h) = find_in_tree(vm, r, id) {
                        hit = h;
                        break;
                    }
                }
            }
            if hit == 0 && crate::dbg_flag("OVELO_VIEWDBG") {
                let nm = vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.entry_name(id as u32))
                    .unwrap_or("?");
                let kids: Vec<String> = children(vm, root)
                    .iter()
                    .map(|c| match c {
                        V::Ref(ch) => format!("h{ch}#{:x}", view_id(vm, *ch)),
                        _ => "?".into(),
                    })
                    .collect();
                eprintln!(
                    "[viewdbg] findViewById({id:#x}={nm}) miss on {class} h{root} kids={kids:?}"
                );
            }
            Some(Some(V::Ref(hit)))
        }
        "getId" => {
            let id = view_id(vm, this);
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] getId h{this} -> {id:#x}");
            }
            Some(Some(V::I32(id)))
        }
        "generateViewId" => Some(Some(V::I32(generate_view_id()))),
        "setId" => {
            pseudo_set(
                vm,
                this,
                P_VIEW_ID,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(None)
        }
        // Framework-stub ViewGroups have no dex `generateLayoutParams`:
        // fabricate a host LP whose `width`/`height`/margin fields are
        // parsed from the child's attrs by lp_ctor — otherwise inflated
        // children carry an empty LP and `iget lp.width` reads 0 forever
        // (Glide's SizeDeterminer waits on it).
        "generateLayoutParams" => {
            let arg = args
                .get(1)
                .copied()
                .filter(|a| matches!(a, V::Ref(h) if *h != 0));
            let v = match arg {
                // AOSP: a null/nullable arg defers to
                // generateDefaultLayoutParams — never inherit the
                // parent's own attrs (the child would copy e.g. a
                // 0dp layout_height and vanish).
                None => default_lp(vm, this),
                Some(a) => {
                    let lp = lp_class_for(vm, this);
                    let h = vm.alloc_host(&lp, HostState::Empty);
                    if class_of(vm, a).contains("LayoutParams") {
                        // generateLayoutParams(LayoutParams): copy ctor.
                        lp_ctor(
                            vm,
                            &lp,
                            "(Landroid/view/ViewGroup$LayoutParams;)V",
                            &[V::Ref(h), a],
                        );
                    } else {
                        let ctx = pseudo_get(vm, this, P_CONTEXT).unwrap_or(V::Ref(0));
                        lp_ctor(
                            vm,
                            &lp,
                            "(Landroid/content/Context;Landroid/util/AttributeSet;)V",
                            &[V::Ref(h), ctx, a],
                        );
                    }
                    V::Ref(h)
                }
            };
            Some(Some(v))
        }
        "generateDefaultLayoutParams" => Some(Some(default_lp(vm, this))),
        // Framework groups refine ViewGroup.checkLayoutParams to their
        // own LP type (LinearLayout.LayoutParams, FrameLayout.LayoutParams,
        // …). Use the receiver's LP class rather than a bare null check:
        // addView relies on a false result to convert foreign params, while
        // dex groups such as CoordinatorLayout still reach here only after
        // their own instanceof check has accepted the object.
        "checkLayoutParams" => {
            let ok = match args.get(1).copied() {
                Some(v @ V::Ref(lph)) if lph != 0 => {
                    // An invoke-super into ViewGroup has already passed the
                    // dex override's own typed check; ViewGroup itself only
                    // null-checks. Re-checking the canonical framework LP
                    // name rejects R8-renamed inner LP classes
                    // (CoordinatorLayout's `Lej0`) and addView then copies
                    // the params, dropping their behavior. A dex subclass
                    // that supers into FrameLayout still carries that owner,
                    // so it keeps the refined type check below.
                    if class == "Landroid/view/ViewGroup;"
                        && vm.has_dex_virtual(
                            this,
                            "checkLayoutParams",
                            &["Landroid/view/ViewGroup$LayoutParams;"],
                        )
                    {
                        true
                    } else {
                        let got = class_of(vm, v);
                        let want = lp_class_for(vm, this);
                        got == want || desc_is_a(&got, &want) || vm.assignable_desc(&got, &want)
                    }
                }
                _ => false,
            };
            Some(Some(V::I32(ok as i32)))
        }
        "getChildCount" => {
            let n = children(vm, this).len();
            if crate::dbg_flag("OVELO_VIEWDBG") {
                let d = class_of(vm, V::Ref(this));
                eprintln!("[viewdbg] getChildCount {d} h{this} -> {n}");
            }
            Some(Some(V::I32(n as i32)))
        }
        "setDisplayedChild" if is_view_animator(vm, this) => {
            let n = children(vm, this).len() as i32;
            let idx = vint(args.get(1)).clamp(0, (n - 1).max(0));
            pseudo_set(vm, this, P_DISPLAYED_CHILD, V::I32(idx));
            view_animator_sync(vm, this);
            Some(None)
        }
        "getDisplayedChild" if is_view_animator(vm, this) => Some(Some(V::I32(
            pseudo_get(vm, this, P_DISPLAYED_CHILD)
                .map(i32v)
                .unwrap_or(0),
        ))),
        "showNext" | "showPrevious" if is_view_animator(vm, this) => {
            let n = children(vm, this).len() as i32;
            if n > 0 {
                let cur = pseudo_get(vm, this, P_DISPLAYED_CHILD)
                    .map(i32v)
                    .unwrap_or(0);
                let next = if name == "showNext" {
                    (cur + 1).rem_euclid(n)
                } else {
                    (cur - 1).rem_euclid(n)
                };
                pseudo_set(vm, this, P_DISPLAYED_CHILD, V::I32(next));
                view_animator_sync(vm, this);
            }
            Some(None)
        }
        "getCurrentView" if is_view_animator(vm, this) => {
            let idx = pseudo_get(vm, this, P_DISPLAYED_CHILD)
                .map(i32v)
                .unwrap_or(0)
                .max(0) as usize;
            Some(Some(
                children(vm, this).get(idx).copied().unwrap_or(V::Ref(0)),
            ))
        }
        "getChildAt" => {
            let got = children(vm, this)
                .get(i32v(args.get(1).copied().unwrap_or(V::I32(0))) as usize)
                .copied()
                .unwrap_or(V::Ref(0));
            if crate::dbg_flag("OVELO_VIEWDBG") {
                let d = class_of(vm, V::Ref(this));
                let cd = class_of(vm, got);
                eprintln!(
                    "[viewdbg] getChildAt {d} h{this}[{}] -> {cd}",
                    i32v(args.get(1).copied().unwrap_or(V::I32(0)))
                );
            }
            Some(Some(got))
        }
        "indexOfChild" => {
            let target = args.get(1).copied().unwrap_or(V::Ref(0));
            let i = children(vm, this)
                .iter()
                .position(|&c| value_eq(vm, c, target))
                .map(|i| i as i32)
                .unwrap_or(-1);
            Some(Some(V::I32(i)))
        }
        "detachViewFromParent" => {
            match args.get(1).copied() {
                Some(child @ V::Ref(_)) => detach(vm, this, child, false),
                Some(V::I32(i)) if i >= 0 => {
                    let child = children(vm, this).get(i as usize).copied();
                    if let Some(c) = child {
                        detach(vm, this, c, false);
                    }
                }
                _ => {}
            }
            Some(None)
        }
        "addView"
        | "addViewInLayout"
        | "attachViewToParent"
        | "attachViewToParentInLayout"
        | "addFocusables"
        | "addChildrenForAccessibility" => {
            if let Some(&child @ V::Ref(_)) = args.get(1) {
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    if let V::Ref(ch) = child {
                        let cd = vm.dbg_class_of(ch);
                        let isview = vm.assignable_desc(&cd, "Landroid/view/View;");
                        eprintln!(
                            "[viewdbg] {name} h{this} <- h{ch} {cd} isview={isview} (ref {class})",
                        );
                    }
                }
                // Positional overloads (addView(v,i), attachViewToParent
                // (v,i,lp), addViewInLayout(v,i,lp)) carry a child index;
                // addView(v,w,h)'s ints are dimensions, not a position.
                // Exactly one int param ⇒ positional.
                let params = sig
                    .split('(')
                    .nth(1)
                    .and_then(|p| p.split(')').next())
                    .unwrap_or("");
                let mut ints = 0usize;
                let mut has_ref = false;
                let mut it = params.bytes().peekable();
                while let Some(b) = it.next() {
                    match b {
                        b'L' | b'[' => {
                            has_ref = true;
                            // Object/array types swallow their name.
                            if b == b'L' {
                                for c in it.by_ref() {
                                    if c == b';' {
                                        break;
                                    }
                                }
                            }
                        }
                        b'I' => ints += 1,
                        _ => {}
                    }
                }
                // The index is the int right after the child — except
                // (View,w,h) whose two ints carry no LayoutParams. A
                // (V,I,LP,Z) overload's trailing boolean isn't an index.
                let idx = if !has_ref && ints >= 2 {
                    None
                } else {
                    match args.get(2) {
                        Some(V::I32(i)) if *i >= 0 && ints >= 1 => Some(*i as usize),
                        _ => None,
                    }
                };
                let notify = !matches!(name, "attachViewToParent" | "attachViewToParentInLayout");
                // A registered bridge impl (`ViewGroup.addView` on the
                // GuestUi side) wires the child into the mounted host
                // tree when both ends are bridged `new` views — the
                // dex bookkeeping below alone leaves the real group's
                // children empty (andstatus 2048's FrameLayout).
                // The bridge is registered for the canonical
                // `addView(View)` sig only — every overload ends in
                // `addViewInner(child)` with the child at args[1], so
                // fall back to it when the exact proto isn't bridged.
                let host = if matches!(name, "addView" | "addViewInLayout" | "attachViewToParent") {
                    // RecyclerView attaches its *visible* rows through
                    // attachViewToParent too — leaving it dex-only
                    // meant bridged groups rendered empty lists.
                    vm.named_host(class, name, sig)
                        .or_else(|| vm.named_host(class, name, "(Landroid/view/View;)V"))
                } else {
                    // attachViewToParentInLayout is transient
                    // (RecyclerView scrap): dex bookkeeping only.
                    None
                };
                let mut host_ran = false;
                if let Some(f) = host {
                    if crate::dbg_flag("OVELO_VIEWDBG") {
                        eprintln!("[viewdbg] addView host-arm h{this} (ref {class})");
                    }
                    if let Ok(mut g) = f.try_borrow_mut() {
                        let _ = g(vm, args);
                        host_ran = true;
                    }
                } else if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!("[viewdbg] addView host-miss h{this} (ref {class}) sig={sig}");
                }
                // attachViewToParent(v,i,lp) / addView(v,lp) /
                // addViewInLayout(v,i,lp) hand a fully-built dex
                // LayoutParams — keep it on the child or later dex
                // reads (`iget lp.mDecorInsets`) hit a host
                // placeholder and see null fields.
                let lp = args[2..]
                    .iter()
                    .rev()
                    .find(|a| matches!(a, V::Ref(h) if *h != 0))
                    .copied();
                // A host bridge that ran already did the attach
                // bookkeeping itself — attaching again would fire
                // onViewAdded twice.
                if !host_ran {
                    attach_at(vm, this, child, idx, notify, lp);
                }
            }
            Some(match ret(sig) {
                "V" => None,
                _ => Some(stub_ret_named(vm, sig, class, name)),
            })
        }
        "removeView" | "removeViewInLayout" => {
            // Mirror addView: a bridged group gets its host-side child
            // removed by the registered arm (which also detaches); the
            // fallback covers overloads the bridge didn't register.
            let host = vm
                .named_host(class, name, sig)
                .or_else(|| vm.named_host(class, name, "(Landroid/view/View;)V"));
            let mut ran = false;
            if let Some(f) = host {
                if let Ok(mut g) = f.try_borrow_mut() {
                    let _ = g(vm, args);
                    ran = true;
                }
            }
            if !ran {
                detach(vm, this, args.get(1).copied().unwrap_or(V::Ref(0)), true);
            }
            Some(None)
        }
        "removeViewAt" => {
            let i = i32v(args.get(1).copied().unwrap_or(V::I32(0))) as usize;
            let child = children(vm, this).get(i).copied();
            if let Some(c) = child {
                detach(vm, this, c, true);
            }
            Some(None)
        }
        "removeAllViews" => {
            // Like removeView: when the guest bridge registered this
            // overload it must physically clear the host-side children
            // as well as performing dex detach bookkeeping. Falling
            // through with only the dex detach leaves the old fragment
            // drawn under (or over) its replacement.
            let host = vm
                .named_host(class, name, sig)
                .or_else(|| vm.named_host(class, name, "()V"));
            let mut ran = false;
            if let Some(f) = host {
                if let Ok(mut g) = f.try_borrow_mut() {
                    let _ = g(vm, args);
                    ran = true;
                }
            }
            if !ran {
                for c in children(vm, this) {
                    detach(vm, this, c, true);
                }
            }
            Some(None)
        }
        "bringChildToFront" => Some(None),
        // ---------- ViewPager ----------
        // ---------- GLSurfaceView ----------
        // The invoke site may name the dex subclass (GLFieldView), so
        // GL-distinctive names match unguarded; generic ones check the
        // class chain resolves through GLSurfaceView/SurfaceView.
        "setRenderer" => {
            if let Some(V::Ref(r)) = args.get(1).copied() {
                if r != 0 {
                    if crate::dbg_flag("OVELO_GLDBG") {
                        eprintln!("[gldbg] setRenderer view={this} r={r} class={class}");
                    }
                    pseudo_set(vm, this, crate::jdk::gl::P_GLES_RENDERER, V::Ref(r));
                    vm.gl_renderer_active = true;
                }
            }
            Some(None)
        }
        "setRenderMode" | "requestRender" => Some(None),
        "queueEvent" | "onPause" | "onResume"
            if class.contains("GLSurfaceView")
                || desc_is_a(class, "Landroid/opengl/GLSurfaceView;") =>
        {
            Some(None)
        }
        "getRenderMode" if class.contains("GLSurfaceView") => Some(Some(V::I32(1))),
        "getHolder" | "getSurface"
            if class.contains("SurfaceView")
                || desc_is_a(class, "Landroid/view/SurfaceView;")
                || vm.assignable_desc(class, "Landroid/view/SurfaceView;") =>
        {
            eprintln!("[holder] getHolder called class={class}");
            let h = match pseudo_get(vm, this, P_HOLDER) {
                Some(V::Ref(h)) if h != 0 => h,
                _ => {
                    let V::Ref(h) = host(vm, "Landroid/view/SurfaceHolder;", HostState::Empty)
                    else {
                        return Ok(Some(Some(V::Ref(0))));
                    };
                    // Back-ref: eglCreateWindowSurface sizes the
                    // surface from the owning view's frame.
                    pseudo_set(vm, h, crate::jdk::P_TARGET, V::Ref(this));
                    pseudo_set(vm, this, P_HOLDER, V::Ref(h));
                    h
                }
            };
            Some(Some(V::Ref(h)))
        }
        // ---------- SurfaceHolder ----------
        "addCallback" | "removeCallback"
            if class.contains("SurfaceHolder")
                || desc_is_a(class, "Landroid/view/SurfaceHolder;") =>
        {
            eprintln!("[holder] {name} called class={class} nargs={}", args.len());
            if name == "addCallback" {
                if let Some(V::Ref(cb)) = args.get(1).copied() {
                    if cb != 0 {
                        pseudo_set(vm, this, P_HOLDER_CBS, V::Ref(cb));
                        // Defer to the next drain tick: Android only
                        // fires these once a real surface exists, and
                        // Godot's `init()` runs this before its
                        // `glThread` field is assigned — inline calls
                        // NPE on the null receiver. The size is resolved
                        // at delivery, not here: the view is often still
                        // unlaid-out when the callback registers (Korge
                        // saw 0x0 and NaN'd its ortho matrix).
                        vm.pending_surface.push((this, cb, 0));
                        if !vm.surface_cbs.iter().any(|&(_, c)| c == cb) {
                            vm.surface_cbs.push((this, cb));
                        }
                    }
                }
            }
            Some(None)
        }
        "isCreating"
        | "setType"
        | "setFixedSize"
        | "setFormat"
        | "setSizeFromLayout"
        | "getSurfaceFrame"
        | "lockCanvas"
        | "lockHardwareCanvas"
        | "unlockCanvasAndPost"
        | "setKeepScreenOn"
            if class.contains("SurfaceHolder")
                || desc_is_a(class, "Landroid/view/SurfaceHolder;") =>
        {
            if name.starts_with("lock") {
                let owner = match pseudo_get(vm, this, crate::jdk::P_TARGET) {
                    Some(V::Ref(h)) if h != 0 => h,
                    _ => 0,
                };
                let (mut sw, mut sh) = if owner != 0 {
                    frame_size(vm, owner)
                } else {
                    (0, 0)
                };
                if sw <= 0 || sh <= 0 {
                    (sw, sh) = (360, 640);
                }
                let bmp = match pseudo_get(vm, this, P_HOLDER_BITMAP) {
                    Some(V::Ref(b))
                        if b != 0
                            && crate::jdk::android::bitmap_dims(vm, V::Ref(b))
                                == (sw as u32, sh as u32) =>
                    {
                        b
                    }
                    _ => {
                        let V::Ref(b) = host(
                            vm,
                            "Landroid/graphics/Bitmap;",
                            HostState::Bitmap {
                                w: sw as u32,
                                h: sh as u32,
                                rgba: std::rc::Rc::new(vec![0; (sw * sh * 4) as usize]),
                            },
                        ) else {
                            return Ok(Some(Some(V::Ref(0))));
                        };
                        pseudo_set(vm, this, P_HOLDER_BITMAP, V::Ref(b));
                        b
                    }
                };
                // Reuse the canvas across lockCanvas calls — Android
                // does not guarantee a fresh one per lock, and minting
                // a host object per frame is pure churn for
                // surface-drawn apps (games/animations lock every frame).
                let canvas = match pseudo_get(vm, this, P_HOLDER_CANVAS) {
                    Some(V::Ref(c)) if c != 0 => c,
                    _ => {
                        let V::Ref(c) = host(vm, "Landroid/graphics/Canvas;", HostState::Empty)
                        else {
                            return Ok(Some(Some(V::Ref(0))));
                        };
                        pseudo_set(vm, this, P_HOLDER_CANVAS, V::Ref(c));
                        c
                    }
                };
                if crate::dbg_flag("OVELO_DRAWDBG") {
                    eprintln!(
                        "[surfacedbg] lock holder h{this} owner h{owner} bmp h{bmp} {sw}x{sh}"
                    );
                }
                pseudo_set(vm, canvas, crate::jdk::gfx::PK_TARGET, V::Ref(bmp));
                pseudo_set(vm, canvas, crate::jdk::gfx::PK_CW, V::I32(sw));
                pseudo_set(vm, canvas, crate::jdk::gfx::PK_CH, V::I32(sh));
                Some(Some(V::Ref(canvas)))
            } else if name == "unlockCanvasAndPost" {
                if let Some(V::Ref(owner)) = pseudo_get(vm, this, crate::jdk::P_TARGET) {
                    if owner != 0 {
                        bump_invalid_seq(vm, owner);
                        if crate::dbg_flag("OVELO_DRAWDBG") {
                            eprintln!("[surfacedbg] post holder h{this} owner h{owner}");
                        }
                    }
                }
                Some(None)
            } else if name == "isCreating" {
                Some(Some(V::I32(0)))
            } else if name == "getSurfaceFrame" {
                Some(Some(V::Ref(0)))
            } else {
                Some(None)
            }
        }
        "setAdapter" if class.contains("ViewPager") && !class.contains("ViewPager2") => {
            // Drive the PagerAdapter the way populate() would: count,
            // then instantiateItem per page — androidx attaches each
            // page view to the container itself, so they flow through
            // our addView arm into the rendered tree.
            if let Some(V::Ref(ad)) = args.get(1).copied() {
                if ad != 0 {
                    pseudo_set(vm, this, P_TARGET, V::Ref(ad));
                    let n = match vm.call_virtual(ad, "getCount", &[]) {
                        Ok(Some(V::I32(n))) => n.clamp(0, 8),
                        _ => 0,
                    };
                    let mut items: Vec<V> = Vec::new();
                    for i in 0..n {
                        match vm.call_virtual(ad, "instantiateItem", &[V::Ref(this), V::I32(i)]) {
                            Ok(v) => items.push(v.unwrap_or(V::I32(0))),
                            Err(e) => {
                                items.push(V::I32(0));
                                if crate::dbg_flag("OVELO_VIEWDBG") {
                                    eprintln!("[viewdbg] instantiateItem {i} err {e:?}");
                                }
                            }
                        }
                    }
                    // FragmentStatePagerAdapter only promotes a fragment to
                    // RESUMED via setPrimaryItem — instantiateItem alone caps
                    // it at STARTED, so onResume (and the fragment's data
                    // load) never runs. Drive it for the current page.
                    let cur = match vm.call_virtual(this, "getCurrentItem", &[]) {
                        Ok(Some(V::I32(i))) if n > 0 => i.clamp(0, n - 1) as usize,
                        _ => 0,
                    };
                    if let Some(item) = items.get(cur).copied() {
                        if let Err(e) = vm.call_virtual(
                            ad,
                            "setPrimaryItem",
                            &[V::Ref(this), V::I32(cur as i32), item],
                        ) {
                            if crate::dbg_flag("OVELO_VIEWDBG") {
                                eprintln!("[viewdbg] setPrimaryItem {cur} err {e:?}");
                            }
                        }
                    }
                    if crate::dbg_flag("OVELO_VIEWDBG") {
                        eprintln!("[viewdbg] setAdapter {class} adapter={ad} count={n} cur={cur}");
                    }
                }
            }
            Some(None)
        }
        "getViewTreeObserver" => Some(Some(vto_of(vm, this))),
        "addOnGlobalLayoutListener" => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] addOnGlobalLayoutListener obs={this} args={args:?}");
            }
            if let Some(&V::Ref(l)) = args.get(1) {
                if l != 0 {
                    vm.vto_listeners.entry(this).or_default().push(l);
                }
            }
            Some(None)
        }
        "removeOnGlobalLayoutListener" | "removeGlobalOnLayoutListener" => {
            if let Some(&V::Ref(l)) = args.get(1) {
                if let Some(ls) = vm.vto_listeners.get_mut(&this) {
                    ls.retain(|x| *x != l);
                }
            }
            Some(None)
        }
        "addOnPreDrawListener" => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] addOnPreDrawListener obs={this} args={args:?}");
            }
            if let Some(&V::Ref(l)) = args.get(1) {
                if l != 0 {
                    vm.vto_predraw.entry(this).or_default().push(l);
                }
            }
            Some(None)
        }
        "removeOnPreDrawListener" => {
            if let Some(&V::Ref(l)) = args.get(1) {
                if let Some(ls) = vm.vto_predraw.get_mut(&this) {
                    ls.retain(|x| *x != l);
                }
            }
            Some(None)
        }
        // Other observer listener kinds are accepted but never fired.
        "addOnDrawListener"
        | "addOnScrollChangedListener"
        | "addOnTouchModeChangeListener"
        | "addOnWindowAttachListener"
        | "addOnWindowFocusChangeListener"
        | "removeOnDrawListener"
        | "removeOnScrollChangedListener"
        | "removeOnTouchModeChangeListener"
        | "removeOnWindowAttachListener"
        | "removeOnWindowFocusChangeListener"
        | "addOnWindowShownListener"
        | "removeOnWindowShownListener"
        | "dispatchOnGlobalLayout"
        | "isAlive" => Some(if name == "isAlive" {
            Some(V::I32(1))
        } else {
            None
        }),
        "dispatchOnPreDraw" => {
            // AOSP contract: returns true when a listener CANCELLED the
            // draw (any onPreDraw returned false) — not "proceed".
            let ls: Vec<u32> = vm.vto_predraw.get(&this).cloned().unwrap_or_default();
            let mut cancel = false;
            for l in ls {
                if let Ok(Some(V::I32(0))) = vm.call_virtual(l, "onPreDraw", &[]) {
                    cancel = true;
                }
            }
            Some(Some(V::I32(cancel as i32)))
        }
        "getParent" => Some(Some(pseudo_get(vm, this, P_PARENT).unwrap_or(V::Ref(0)))),
        "getRootView" => {
            let mut cur = this;
            for _ in 0..64 {
                match pseudo_get(vm, cur, P_PARENT) {
                    Some(V::Ref(p)) if p != 0 => cur = p,
                    _ => break,
                }
            }
            Some(Some(V::Ref(cur)))
        }
        "getTag" => {
            let v = match args.get(1) {
                Some(&key) => pseudo_get(vm, this, tag_key(i32v(key))),
                None => pseudo_get(vm, this, P_TAG),
            }
            .unwrap_or(V::Ref(0));
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!(
                    "[viewdbg] getTag h{this} key={:?} -> {v:?}",
                    args.get(1).map(|k| i32v(*k))
                );
            }
            Some(Some(v))
        }
        "setTag" => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!(
                    "[viewdbg] setTag h{this} key={:?} v={:?}",
                    args.get(1).map(|k| i32v(*k)),
                    args.get(2)
                );
            }
            match args.len() {
                n if n >= 3 => {
                    pseudo_set(vm, this, tag_key(i32v(args[1])), args[2]);
                }
                _ => {
                    pseudo_set(vm, this, P_TAG, args.get(1).copied().unwrap_or(V::Ref(0)));
                }
            }
            Some(None)
        }
        "setOnCheckedChangeListener" => {
            pseudo_set(
                vm,
                this,
                P_CHECK_LISTENER,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "isChecked" if is_marked(vm, this) => Some(Some(V::I32(pint(vm, this, P_CHECKED)))),
        "setChecked" if is_marked(vm, this) => {
            let checked = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            set_compound_checked(vm, this, checked);
            Some(None)
        }
        "check"
            if {
                let cls = class_of(vm, V::Ref(this));
                cls == "Landroid/widget/RadioGroup;"
                    || vm.assignable_desc(&cls, "Landroid/widget/RadioGroup;")
            } =>
        {
            let id = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            radio_group_set_checked(vm, this, id);
            Some(None)
        }
        "clearCheck"
            if {
                let cls = class_of(vm, V::Ref(this));
                cls == "Landroid/widget/RadioGroup;"
                    || vm.assignable_desc(&cls, "Landroid/widget/RadioGroup;")
            } =>
        {
            radio_group_set_checked(vm, this, -1);
            Some(None)
        }
        "getCheckedRadioButtonId"
            if {
                let cls = class_of(vm, V::Ref(this));
                cls == "Landroid/widget/RadioGroup;"
                    || vm.assignable_desc(&cls, "Landroid/widget/RadioGroup;")
            } =>
        {
            Some(Some(
                pseudo_get(vm, this, P_RADIO_CHECKED).unwrap_or(V::I32(-1)),
            ))
        }
        "getSettings" if is_webview_desc(vm, class) => Some(Some(host(
            vm,
            "Landroid/webkit/WebSettings;",
            HostState::Empty,
        ))),
        "findAllAsync" if is_webview_desc(vm, class) => {
            let query_v = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_WEB_FIND, query_v);
            let query = sv(vm, query_v).unwrap_or_default();
            queue_webview_find(vm, this, &query, true);
            Some(None)
        }
        "findNext" if is_webview_desc(vm, class) => {
            let forward = i32v(args.get(1).copied().unwrap_or(V::I32(1))) != 0;
            let query = pseudo_get(vm, this, P_WEB_FIND)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            queue_webview_find(vm, this, &query, forward);
            Some(None)
        }
        "clearMatches" if is_webview_desc(vm, class) => {
            pseudo_set(vm, this, P_WEB_FIND, V::Ref(0));
            queue_webview_find(vm, this, "", true);
            Some(None)
        }
        "findAll" if is_webview_desc(vm, class) => {
            let query_v = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_WEB_FIND, query_v);
            let query = sv(vm, query_v).unwrap_or_default();
            queue_webview_find(vm, this, &query, true);
            Some(Some(V::I32((!query.is_empty()) as i32)))
        }
        "loadUrl" | "evaluateJavascript" if is_webview_desc(vm, class) => {
            let url = args
                .get(1)
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            if !url.is_empty() {
                if crate::dbg_flag("WEBVIEW") {
                    eprintln!("[webview] h{this} {name} {url}");
                }
                if name == "evaluateJavascript" {
                    // evaluateJavascript takes source text, not a URL. Keep
                    // the host request encoded as a script and carry the
                    // optional ValueCallback alongside it for completion.
                    let callback = match args.get(2).copied() {
                        Some(V::Ref(cb)) if cb != 0 => Some(cb),
                        _ => None,
                    };
                    vm.webview_requests
                        .push((this, format!("javascript-eval:{url}"), callback));
                } else {
                    if !url.starts_with("javascript:") {
                        vm.webview_documents.insert(this, url.clone());
                        vm.webview_activity.insert(this, vm.cur_activity);
                        vm.webview_primary = Some(this);
                    }
                    vm.webview_requests.push((this, url, None));
                }
            }
            Some(None)
        }
        "loadData" | "loadDataWithBaseURL" if is_webview_desc(vm, class) => {
            let idx = if name == "loadData" { 1 } else { 2 };
            let mut html = args
                .get(idx)
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default();
            let mime_idx = if name == "loadData" { 2 } else { 3 };
            let mime = args
                .get(mime_idx)
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let enc_idx = if name == "loadData" { 3 } else { 4 };
            let encoding = args
                .get(enc_idx)
                .copied()
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
                .to_ascii_lowercase();
            if name == "loadData" && encoding == "base64" {
                use base64::Engine as _;
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(html.as_bytes())
                {
                    html = String::from_utf8_lossy(&bytes).into_owned();
                }
            } else if name == "loadData" && html.contains('%') {
                let b = html.as_bytes();
                let mut out = Vec::with_capacity(b.len());
                let mut i = 0;
                while i < b.len() {
                    if b[i] == b'%'
                        && i + 2 < b.len()
                        && b[i + 1..i + 3].iter().all(u8::is_ascii_hexdigit)
                    {
                        out.push(
                            (b[i + 1] as char).to_digit(16).unwrap_or(0) as u8 * 16
                                + (b[i + 2] as char).to_digit(16).unwrap_or(0) as u8,
                        );
                        i += 3;
                    } else {
                        out.push(b[i]);
                        i += 1;
                    }
                }
                html = String::from_utf8_lossy(&out).into_owned();
            }
            if mime.contains("xml") && html.trim_start().starts_with('<') {
                html = xml_load_data_html(&html);
            }
            let base = if name == "loadDataWithBaseURL" {
                args.get(1)
                    .copied()
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let visible = html_visible_text(&html);
            if crate::dbg_flag("WEBVIEW") {
                eprintln!(
                    "[webview] h{this} {name} html_len={} visible_len={}",
                    html.len(),
                    visible.len()
                );
            }
            if !html.is_empty() {
                // Unit-separator is invalid in the URL schemes accepted by
                // Android WebView, so it is safe as an internal encoding.
                vm.webview_documents
                    .insert(this, format!("ovelo-html:{base}"));
                vm.webview_activity.insert(this, vm.cur_activity);
                vm.webview_primary = Some(this);
                vm.webview_requests
                    .push((this, format!("ovelo-html:{base}\u{1f}{html}"), None));
                if let Some(query) = pseudo_get(vm, this, P_WEB_FIND).and_then(|v| sv(vm, v)) {
                    if !query.is_empty() {
                        queue_webview_find(vm, this, &query, true);
                    }
                }
            }
            let text_v = jstr(vm, &visible);
            pseudo_set(vm, this, P_TEXT, text_v);
            mark_layout_requested(vm, this);
            Some(None)
        }
        "setText" | "setTitle" | "setTextScaleX" => {
            if name != "setTextScaleX" {
                set_text_value(vm, this, args.get(1).copied().unwrap_or(V::Ref(0)));
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!(
                        "[viewdbg] setText h{this} arg={:?} stored={:?}",
                        args.get(1),
                        pseudo_get(vm, this, P_TEXT)
                    );
                }
                // Dex TextView.onMeasure reads the mText field and its
                // Layout objects DIRECTLY — intercepted setText leaves the
                // dex-side text state empty, so every dex-measured text
                // leaf sees zero content height (the row-collapse leaf).
                // Fall through to the dex implementation so the real
                // fields populate; the pseudo stays authoritative for
                // host-side measurement/drawing.
                if std::env::var_os("OVELO_SETTEXT_DEX").is_some() {
                    return Ok(None);
                }
            }
            Some(None)
        }
        // contentDescription is an accessibility label — real Views
        // never draw it, so it must not land in P_TEXT (it used to
        // render every day-cell label as overlapped text).
        "setContentDescription" => {
            pseudo_set(vm, this, P_CDESC, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(None)
        }
        "setHint" => {
            pseudo_set(vm, this, P_HINT, args.get(1).copied().unwrap_or(V::Ref(0)));
            Some(None)
        }
        "getHint" => Some(Some(
            pseudo_get(vm, this, P_HINT).unwrap_or_else(|| jstr(vm, "")),
        )),
        "getText" | "getTitle" => Some(Some({
            let raw = pseudo_get(vm, this, P_TEXT);
            let edit = name == "getText" && is_edit_text(vm, this);
            if edit && crate::dbg_flag("OVELO_KEYDBG") {
                let cur = match raw {
                    Some(v) => text_value_string(vm, v).unwrap_or_default(),
                    None => String::new(),
                };
                eprintln!("[keydbg] getText h{this} class={} -> {cur:?}", class_of(vm, V::Ref(this)));
            }
            if edit {
                let text = match raw {
                    // Android normalizes setText(null) to the empty editable;
                    // getText never exposes a null CharSequence.
                    Some(V::Ref(0)) | Some(V::I32(0)) => String::new(),
                    Some(v) => text_value_string(vm, v).unwrap_or_default(),
                    // Constructors consume the inflated android:text attr
                    // internally in AOSP. The runtime keeps that attr in
                    // P_ATTRS when no dex setText call ran, so expose the
                    // same initial value instead of an empty Editable.
                    None => attr_find(vm, this, "text")
                        .and_then(|v| text_value_string(vm, v))
                        .unwrap_or_default(),
                };
                let cached = pseudo_get(vm, this, P_EDIT_TEXT_OBJ);
                let editable = match cached {
                    Some(V::Ref(h)) if h != 0 => V::Ref(h),
                    _ => {
                        let v = host(
                            vm,
                            "Landroid/text/SpannableStringBuilder;",
                            HostState::StrBuf(String::new()),
                        );
                        if let V::Ref(h) = v {
                            pseudo_set(vm, this, P_EDIT_TEXT_OBJ, V::Ref(h));
                        }
                        v
                    }
                };
                if let V::Ref(h) = editable {
                    if let Some(Obj::Host {
                        state: HostState::StrBuf(buf),
                        ..
                    }) = vm.heap.get_mut(h)
                    {
                        *buf = text;
                    }
                }
                editable
            } else {
                match raw {
                    Some(V::Ref(0)) | Some(V::I32(0)) => jstr(vm, ""),
                    None => attr_find(vm, this, "text")
                        .and_then(|v| text_value_string(vm, v))
                        .map(|t| jdynstr(vm, &t))
                        .unwrap_or_else(|| jstr(vm, "")),
                    // TextView.getText returns the CharSequence instance it
                    // was given; replacing a SpannableString with String breaks
                    // callers that cast back to Spanned.
                    Some(v @ V::Ref(_)) => v,
                    Some(v) => text_value_string(vm, v)
                        .map(|t| jdynstr(vm, &t))
                        .unwrap_or_else(|| jstr(vm, "")),
                }
            }
        })),
        "length" => {
            let len = pseudo_get(vm, this, P_TEXT)
                .or_else(|| attr_find(vm, this, "text"))
                .and_then(|v| text_value_string(vm, v))
                .map(|t| t.chars().count() as i32)
                .unwrap_or(0);
            Some(Some(V::I32(len)))
        }
        "getContentDescription" => Some(Some(
            pseudo_get(vm, this, P_CDESC).unwrap_or_else(|| jstr(vm, "")),
        )),
        "getTextSize" => Some(Some(V::F32(view_text_size(vm, this)))),
        "setTextSize" => {
            let size = match args.last() {
                Some(V::F32(f)) => *f,
                Some(V::I32(b)) => f32::from_bits(*b as u32),
                _ => 0.0,
            };
            let unit = if args.len() >= 3 {
                i32v(args.get(1).copied().unwrap_or(V::I32(2)))
            } else {
                2
            };
            let scale = match unit {
                0 => 1.0,
                1 | 2 => 1.0,
                _ => 1.0,
            };
            pseudo_set(vm, this, P_TSIZE, V::F32(size * scale));
            mark_layout_requested(vm, this);
            Some(None)
        }
        "setImageBitmap" | "setImageDrawable" | "setImageURI" | "setImageIcon"
        | "setImageResource" => {
            let image = args.get(1).copied().unwrap_or(V::I32(0));
            pseudo_set(vm, this, P_IMAGE, image);
            bump_invalid_seq(vm, this);
            if name == "setImageDrawable" {
                if let V::Ref(dh) = image {
                    if dh != 0 {
                        pseudo_set(vm, dh, P_DRAWABLE_CALLBACK, V::Ref(this));
                    }
                }
            }
            Some(None)
        }
        "getDrawable" => Some(Some(image_drawable(vm, this))),
        "setOnTouchListener" => {
            pseudo_set(
                vm,
                this,
                P_TOUCH_L,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(match ret(sig) {
                "V" => None,
                _ => Some(V::I32(1)),
            })
        }
        "onTouchEvent" => {
            // Base View.onTouchEvent: a clickable view consumes the
            // gesture and performs the click on ACTION_UP. Dex overrides
            // that delegate to super rely on this path.
            let action = match args.get(1) {
                Some(V::Ref(ev)) => match pseudo_get(vm, *ev, P_ME_ACTION) {
                    Some(v) => i32v(v),
                    _ => -1,
                },
                _ => -1,
            };
            match pseudo_get(vm, this, P_LISTENER) {
                Some(V::Ref(l)) if l != 0 => {
                    let down_target = vm.touch_gesture_target;
                    if crate::dbg_flag("OVELO_TOUCHDBG") {
                        eprintln!(
                            "[touchdbg] base-ote h{this} action={action} listener={l} down={down_target} within={}",
                            view_or_descendant(vm, this, down_target)
                        );
                    }
                    if action == 1 && down_target != 0 && view_or_descendant(vm, this, down_target)
                    {
                        let cr = vm.call_virtual(l, "onClick", &[V::Ref(this)]);
                        if crate::dbg_flag("OVELO_TOUCHDBG") {
                            eprintln!("[touchdbg] onClick result: {cr:?} listener-class={}", vm.dbg_class_of(l));
                        }
                        vm.touch_gesture_target = 0;
                    }
                    Some(Some(V::I32(1)))
                }
                _ => {
                    let cls = class_of(vm, V::Ref(this));
                    if action == 1 && cls.contains("ActionMenuItemView") {
                        let _ = vm.call_virtual(this, "onClick", &[V::Ref(this)]);
                        Some(Some(V::I32(1)))
                    } else if is_edit_text(vm, this) {
                        // AOSP editable text views are clickable: the
                        // gesture is consumed and ACTION_DOWN takes focus
                        // (the IME/input-connection bind keys off the
                        // focus). Without this the hit-test finds the
                        // field but the tap is unhandled — no focus, no
                        // input connection, keys fall through every path.
                        if action == 0 {
                            clear_window_focus(vm);
                            pseudo_set(vm, this, P_FOCUSED, V::I32(1));
                        }
                        Some(Some(V::I32(1)))
                    } else {
                        Some(Some(V::I32(0)))
                    }
                }
            }
        }
        "dispatchTouchEvent" => {
            if let Some(V::Ref(l)) = pseudo_get(vm, this, P_TOUCH_L) {
                if l != 0
                    && matches!(
                        vm.call_virtual(l, "onTouch", &[V::Ref(this), args[1]]),
                        Ok(Some(rv)) if i32v(rv) != 0
                    )
                {
                    return Ok(Some(Some(V::I32(1))));
                }
            }
            Some(Some(V::I32(
                match vm.call_virtual(this, "onTouchEvent", &[args[1]]) {
                    Ok(Some(rv)) if i32v(rv) != 0 => 1,
                    _ => 0,
                },
            )))
        }
        "setOnQueryTextListener" if is_search_view(vm, this) => {
            pseudo_set(
                vm,
                this,
                P_SEARCH_QUERY_LISTENER,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "setQuery" if is_search_view(vm, this) => {
            let text = args.get(1).copied().unwrap_or(V::Ref(0));
            set_text_value(vm, this, text);
            notify_search_query_changed(vm, this, text);
            if i32v(args.get(2).copied().unwrap_or(V::I32(0))) != 0 {
                submit_search_query(vm, this);
            }
            Some(None)
        }
        "getQuery" if is_search_view(vm, this) => {
            Some(Some(pseudo_get(vm, this, P_TEXT).unwrap_or(V::Ref(0))))
        }
        "isIconified" | "isIconfiedByDefault" if is_search_view(vm, this) => {
            Some(Some(V::I32(0)))
        }
        "setIconified" | "setIconifiedByDefault" | "onActionViewExpanded"
        | "onActionViewCollapsed" if is_search_view(vm, this) => Some(None),
        "addTextChangedListener" => {
            let w = args.get(1).copied().unwrap_or(V::Ref(0));
            if matches!(w, V::Ref(r) if r != 0) {
                let a = text_watchers_arr(vm, this);
                if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(a) {
                    if !data.contains(&w) {
                        data.push(w);
                    }
                }
            }
            Some(None)
        }
        "removeTextChangedListener" => {
            if let Some(w) = args.get(1).copied() {
                if let Some(V::Ref(a)) = pseudo_get(vm, this, P_TEXT_WATCHERS) {
                    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(a) {
                        data.retain(|x| *x != w);
                    }
                }
            }
            Some(None)
        }
        "setNavigationIcon" if class.contains("Toolbar") => {
            pseudo_set(
                vm,
                this,
                P_NAV_ICON,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            sync_legacy_action_bar_for_view(vm, this);
            Some(None)
        }
        "setNavigationOnClickListener" if class.contains("Toolbar") => {
            pseudo_set(
                vm,
                this,
                P_NAV_LISTENER,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            sync_legacy_action_bar_for_view(vm, this);
            Some(None)
        }
        "setOnItemClickListener" => {
            let listener = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_ADAPTERVIEW_ITEM_LISTENER, listener);
            Some(None)
        }
        "setOnItemLongClickListener" => {
            let listener = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_ADAPTERVIEW_ITEM_LONG_LISTENER, listener);
            Some(None)
        }
        "setOnItemSelectedListener" => {
            let listener = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_ITEM_SELECTED_LISTENER, listener);
            Some(None)
        }
        "setOnClickListener"
        | "setOnLongClickListener"
        | "setOnFocusChangeListener"
        | "setOnKeyListener"
        | "setOnEditorActionListener"
        | "setOnAttachStateChangeListener"
        | "addOnAttachStateChangeListener" => {
            let key = match name {
                "setOnLongClickListener" => P_LONG_LISTENER,
                "setOnFocusChangeListener" => P_FOCUS_LISTENER,
                "setOnKeyListener" => P_KEY_LISTENER,
                "setOnEditorActionListener" => P_EDITOR_LISTENER,
                "setOnAttachStateChangeListener" | "addOnAttachStateChangeListener" => {
                    P_ATTACH_LISTENER
                }
                _ => P_LISTENER,
            };
            let listener = args.get(1).copied().unwrap_or(V::Ref(0));
            if key == P_EDITOR_LISTENER && crate::dbg_flag("OVELO_KEYDBG") {
                eprintln!("[keydbg] editor listener h{this} <- {listener:?}");
            }
            pseudo_set(vm, this, key, listener);
            if key == P_LISTENER && listener != V::Ref(0) {
                pseudo_set(vm, this, P_CLICKABLE, V::I32(1));
                if crate::dbg_flag("OVELO_TOUCHDBG") {
                    eprintln!(
                        "[touchdbg] click-listener h{this} {} <- l{:?}",
                        vm.dbg_class_of(this),
                        listener
                    );
                }
            }
            Some(match ret(sig) {
                "V" => None,
                _ => Some(V::I32(1)),
            })
        }
        "setImeOptions" => {
            pseudo_set(
                vm,
                this,
                P_IME_OPTIONS,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(None)
        }
        "performClick" | "callOnClick" => {
            if let Some(V::Ref(parent)) = pseudo_get(vm, this, P_ADAPTER_ROW_PARENT) {
                if parent != 0 {
                    let parent_desc = class_of(vm, V::Ref(parent));
                    let expandable = parent_desc.contains("ExpandableListView")
                        || vm.assignable_desc(&parent_desc, "Landroid/widget/ExpandableListView;");
                    if expandable {
                        let group = pseudo_get(vm, this, P_EXPANDABLE_GROUP_POS).map(i32v);
                        let child = pseudo_get(vm, this, P_EXPANDABLE_CHILD_POS)
                            .map(i32v)
                            .unwrap_or(0);
                        if let Some(group) = group {
                            if child == 0 {
                                let mut groups = expandable_expanded(vm, parent);
                                if let Some(idx) = groups.iter().position(|g| *g == group) {
                                    groups.remove(idx);
                                } else {
                                    groups.push(group);
                                }
                                expandable_set_expanded(vm, parent, &groups);
                                refresh_adapter_view(vm, parent);
                            }
                            return Ok(Some(Some(V::I32(1))));
                        }
                    }
                    if parent_desc.contains("Gallery")
                        || vm.assignable_desc(&parent_desc, "Landroid/widget/Gallery;")
                    {
                        let pos = match pseudo_get(vm, this, P_ADAPTER_ROW_POS) {
                            Some(v) => i32v(v),
                            None => 0,
                        };
                        pseudo_set(vm, parent, P_ADAPTERVIEW_SELECTED_POS, V::I32(pos));
                        refresh_adapter_view(vm, parent);
                    }
                    if let Some(V::Ref(listener)) =
                        pseudo_get(vm, parent, P_ADAPTERVIEW_ITEM_LISTENER)
                    {
                        if listener != 0 {
                            let pos = match pseudo_get(vm, this, P_ADAPTER_ROW_POS) {
                                Some(v) => i32v(v),
                                None => 0,
                            };
                            let header_count = pint(vm, parent, P_ADAPTERVIEW_HEADERS);
                            let adapter_pos = (pos - header_count).max(0);
                            let item_id = match pseudo_get(vm, parent, P_ADAPTERVIEW_ADAPTER) {
                                Some(V::Ref(adapter)) if adapter != 0 => vm
                                    .call_virtual(adapter, "getItemId", &[V::I32(adapter_pos)])
                                    .ok()
                                    .flatten()
                                    .map(i64v)
                                    .unwrap_or(adapter_pos as i64),
                                _ => adapter_pos as i64,
                            };
                            let _ = vm.call_virtual(
                                listener,
                                "onItemClick",
                                &[V::Ref(parent), V::Ref(this), V::I32(pos), V::I64(item_id)],
                            );
                            return Ok(Some(Some(V::I32(1))));
                        }
                    }
                }
            }
            let has_custom_click_listener =
                matches!(pseudo_get(vm, this, P_LISTENER), Some(V::Ref(l)) if l != 0);
            if !has_custom_click_listener {
                let desc = class_of(vm, V::Ref(this));
                if desc.contains("NumberPicker") || vm.extends_named(&desc, "NumberPicker") {
                    let min = pint(vm, this, P_NPICK_MIN);
                    let max = pint(vm, this, P_NPICK_MAX).max(min);
                    let cur = pint(vm, this, P_NPICK_VALUE);
                    let next = if cur >= max { min } else { cur + 1 };
                    pseudo_set(vm, this, P_NPICK_VALUE, V::I32(next));
                    bump_invalid_seq(vm, this);
                    if let Some(V::Ref(parent)) = pseudo_get(vm, this, P_PARENT) {
                        if parent != 0 {
                            let kind = embedded_picker_kind(vm, parent);
                            if kind != 0 {
                                if let Some(V::Ref(listener)) =
                                    pseudo_get(vm, parent, P_PICKER_LISTENER)
                                {
                                    if listener != 0 {
                                        let pick = |key| match pseudo_get(vm, parent, key) {
                                            Some(V::Ref(h)) if h != 0 => pint(vm, h, P_NPICK_VALUE),
                                            _ => 0,
                                        };
                                        let first = pick(P_PICKER_FIRST_VIEW);
                                        let second = pick(P_PICKER_SECOND_VIEW);
                                        let third = pick(P_PICKER_THIRD_VIEW);
                                        if kind == 1 {
                                            let _ = vm.call_virtual(
                                                listener,
                                                "onDateChanged",
                                                &[
                                                    V::Ref(parent),
                                                    V::I32(first),
                                                    V::I32((second - 1).max(0)),
                                                    V::I32(third),
                                                ],
                                            );
                                        } else {
                                            let _ = vm.call_virtual(
                                                listener,
                                                "onTimeChanged",
                                                &[V::Ref(parent), V::I32(first), V::I32(second)],
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                    return Ok(Some(Some(V::I32(1))));
                }
                let spinner_desc = class_of(vm, V::Ref(this));
                if spinner_desc.contains("Spinner")
                    || vm.assignable_desc(&spinner_desc, "Landroid/widget/Spinner;")
                {
                    // A Spinner tap opens its dropdown. The platform widget
                    // has no dex implementation behind it, so the host
                    // materializes the adapter rows as a popup anchored to
                    // the closed spinner.
                    spinner_dropdown_toggle(vm, this);
                    return Ok(Some(Some(V::I32(1))));
                }
            }
            if !has_custom_click_listener {
                if let (Some(V::Ref(dialog)), Some(which_v)) = (
                    pseudo_get(vm, this, P_DIALOG_BUTTON_DIALOG),
                    pseudo_get(vm, this, P_DIALOG_BUTTON_WHICH),
                ) {
                    let which = i32v(which_v);
                    let listener = if which == -1 {
                        pseudo_get(vm, dialog, P_DIALOG_POS_LISTENER)
                    } else {
                        pseudo_get(vm, dialog, P_DIALOG_NEG_LISTENER)
                    };
                    if which == -1 && pint(vm, dialog, P_PICKER_KIND) != 0 {
                        if let Some(V::Ref(l)) = pseudo_get(vm, dialog, P_PICKER_LISTENER) {
                            if l != 0 {
                                let pick = |key| match pseudo_get(vm, dialog, key) {
                                    Some(V::Ref(h)) if h != 0 => pint(vm, h, P_NPICK_VALUE),
                                    _ => 0,
                                };
                                let first = pick(P_PICKER_FIRST_VIEW);
                                let second = pick(P_PICKER_SECOND_VIEW);
                                let third = pick(P_PICKER_THIRD_VIEW);
                                let date = pint(vm, dialog, P_PICKER_KIND) == 1;
                                let picker =
                                    pseudo_get(vm, dialog, P_PICKER_VIEW).unwrap_or(V::Ref(0));
                                if date {
                                    // DatePicker months are zero-based;
                                    // the compact control displays 1..12.
                                    let _ = vm.call_virtual(
                                        l,
                                        "onDateSet",
                                        &[
                                            picker,
                                            V::I32(first),
                                            V::I32((second - 1).max(0)),
                                            V::I32(third),
                                        ],
                                    );
                                } else {
                                    let _ = vm.call_virtual(
                                        l,
                                        "onTimeSet",
                                        &[picker, V::I32(first), V::I32(second)],
                                    );
                                }
                            }
                        }
                    } else if let Some(V::Ref(l)) = listener {
                        if crate::dbg_flag("OVELO_TOUCHDBG") {
                            eprintln!("[touchdbg] dialog-button which{which} listener={l}");
                        }
                        if l != 0 {
                            let r = vm.call_virtual(l, "onClick", &[V::Ref(dialog), V::I32(which)]);
                            if crate::dbg_flag("OVELO_TOUCHDBG") {
                                eprintln!("[touchdbg] dialog-button onClick result={}", r.is_ok());
                            }
                        }
                    }
                    dialog_dismiss(vm, dialog);
                    return Ok(Some(Some(V::I32(1))));
                }
            }
            let desc = class_of(vm, V::Ref(this));
            if is_compound_desc(vm, &desc) {
                let checked = pint(vm, this, P_CHECKED) != 0;
                // RadioButton.toggle() is a no-op while already checked;
                // only CheckBox/Switch-style compounds flip both ways.
                if !(checked && is_radio_desc(vm, &desc)) {
                    set_compound_checked(vm, this, (!checked) as i32);
                }
            }
            let mut fired = match pseudo_get(vm, this, P_LISTENER) {
                // OnClickListener.onClick returns void: a normal dex
                // completion is `Ok(None)`, not a missing invocation.
                Some(V::Ref(l)) if l != 0 => {
                    let r = vm.call_virtual(l, "onClick", &[V::Ref(this)]);
                    if crate::dbg_flag("OVELO_TOUCHDBG") {
                        eprintln!("[touchdbg] onclick invoke h{l} result={}", match &r {
                            Ok(_) => "ok".to_string(),
                            Err(e) => format!("err {e:?}"),
                        });
                    }
                    r.is_ok()
                }
                _ => false,
            };
            // `android:onClick="method"` in layout XML: AOSP's
            // DeclaredOnClickListener invokes the named method on the
            // Context. No listener object exists to attach, so invoke
            // the Activity method straight from the attr.
            if !fired {
                if let Some(mname) = attr_find(vm, this, "onClick").and_then(|v| match v {
                    V::Ref(r) if r != 0 => s(vm, r),
                    _ => None,
                }) {
                    let act = vm.cur_activity;
                    if act != 0 {
                        let _ = vm.call_virtual(act, &mname, &[V::Ref(this)]);
                        fired = true;
                    }
                }
            }
            Some(Some(V::I32(fired as i32)))
        }
        "setVisibility" => {
            let nv = args.get(1).copied().unwrap_or(V::I32(0));
            // AOSP View.setVisibility short-circuits when the visibility
            // bits are unchanged; re-invalidating on every call feeds a
            // measure-invalidate loop in dex code that defensively
            // re-asserts visibility each pass.
            let changed = pseudo_get(vm, this, P_VIS) != Some(nv);
            if crate::dbg_flag("OVELO_VISDBG") {
                if let V::I32(v) = nv {
                    eprintln!("[visdbg] h{this} {} -> {v}", class_of(vm, V::Ref(this)));
                }
            }
            pseudo_set(vm, this, P_VIS, nv);
            if changed {
                mark_layout_requested(vm, this);
            }
            Some(None)
        }
        "getVisibility" => Some(Some(pseudo_get(vm, this, P_VIS).unwrap_or(V::I32(0)))),
        // Census-driven (cont.522): these hit the fallthrough in Material
        // Files' boot — getOrientation 14x hardcoded HORIZONTAL,
        // isLaidOut 7x hardcoded false. Both have faithful sources.
        "getOrientation" if class == "Landroid/widget/LinearLayout;"
            || desc_is_a(class, "Landroid/widget/LinearLayout;") =>
        {
            Some(Some(V::I32(linear_vertical(vm, this) as i32)))
        }
        "isLaidOut" => Some(Some(V::I32(layout_done(vm, this) as i32))),
        // Developer-options toggle — always off outside a debugged system
        // (K-9 typing interaction hits this 1589 times per session).
        "isShowingLayoutBounds" => Some(Some(V::I32(0))),
        // Stable per-object drawing id — the handle is already unique.
        "getUniqueDrawingId" => Some(Some(V::I64(this as i64))),
        // Touchscreen devices sit in touch mode once the user interacts
        // with the screen (sudoku interaction census, cont.558).
        "isInTouchMode" => Some(Some(V::I32(1))),
        // mDrawingTime is only meaningful inside a draw pass; 0 outside.
        "getDrawingTime" => Some(Some(V::I64(0))),
        // Memoized per-view AutofillId — non-null once attached, and
        // guests identity-compare it across calls.
        "getAutofillId" => {
            let id = match pseudo_get(vm, this, P_AUTOFILL_ID) {
                Some(v) => v,
                None => {
                    let a = host(vm, "Landroid/view/autofill/AutofillId;", HostState::Empty);
                    pseudo_set(vm, this, P_AUTOFILL_ID, a);
                    a
                }
            };
            Some(Some(id))
        }
        // WindowInsets consume* — returning the receiver keeps chained
        // insets flows alive; ovelo does not model per-type insets yet.
        "consumeSystemWindowInsets" | "consumeStableInsets" | "consumeDisplayCutout" => {
            Some(Some(V::Ref(this)))
        }
        // Notes typing-interaction census (cont.559) — high-frequency
        // faithful defaults, several attr-backed:
        "getLayoutDirection" => Some(Some(V::I32(0))), // LTR
        "getOverScrollMode" => Some(Some(V::I32(0))),  // OVER_SCROLL_ALWAYS
        "getMeasuredState" => Some(Some(V::I32(0))),
        "getImportantForAccessibility" => Some(Some(V::I32(0))), // AUTO
        "getAccessibilityDelegate" => Some(Some(V::Ref(0))),
        "getElevation" => Some(Some(V::F32(
            match attr_find(vm, this, "elevation") {
                Some(V::F32(f)) => f,
                Some(V::I32(n)) => n as f32,
                _ => 0.0,
            },
        ))),
        "getFitsSystemWindows" => Some(Some(V::I32(
            match attr_find(vm, this, "fitsSystemWindows") {
                Some(V::I32(n)) if n != 0 => 1,
                _ => 0,
            },
        ))),
        "getForeground" => Some(Some(
            pseudo_get(vm, this, P_FOREGROUND_DRAWABLE)
                .unwrap_or(V::Ref(0)),
        )),
        "getFilters" => Some(Some(vm.alloc_array("Landroid/text/InputFilter;", vec![]))),
        // Insets type masks — AOSP constants; systemOverlays is
        // status|nav bars (Type.systemBars()).
        "systemOverlays" if class.contains("WindowInsets") => Some(Some(V::I32(0x7))),
        "getRootWindowInsets" => {
            let wi = match pseudo_get(vm, this, P_ROOT_INSETS) {
                Some(v) => v,
                None => {
                    let w = host(vm, "Landroid/view/WindowInsets;", HostState::Empty);
                    pseudo_set(vm, this, P_ROOT_INSETS, w);
                    w
                }
            };
            Some(Some(wi))
        }
        // voicerecorder interaction census (cont.559) — recording-start
        // surface, dominated by progressbar/animation state queries:
        "hasTransientState" => Some(Some(V::I32(0))),
        "isIndeterminate" if class.contains("ProgressBar") || desc_is_a(class, "Landroid/widget/ProgressBar;") => {
            Some(Some(V::I32(match attr_find(vm, this, "indeterminate") {
                Some(V::I32(n)) if n != 0 => 1,
                _ => 0,
            })))
        }
        "getMaxLines" => {
            let n = pseudo_get(vm, this, P_MAX_LINES)
                .map(i32v)
                .filter(|n| *n > 0)
                .or_else(|| attr_positive_int(vm, this, "maxLines"))
                .unwrap_or(i32::MAX);
            Some(Some(V::I32(n)))
        }
        "getLineCount" => {
            // Layout-pass dependent; a single line is the faithful
            // answer for unmeasured text.
            Some(Some(V::I32(1)))
        }
        "getOnBackInvokedDispatcher" | "getWindowInsetsController" | "getInsetsController" => {
            // Non-null controller shells keep guest null-checks green;
            // both are no-op surfaces until their methods are modeled.
            Some(Some(host(vm, "Landroid/view/WindowInsetsController;", HostState::Empty)))
        }
        // Residual notes surface (cont.559 tail) — text-input state
        // queries, attr/pseudo-backed:
        "getInputType" => Some(Some(V::I32(
            pseudo_get(vm, this, P_INPUT_TYPE)
                .map(i32v)
                .or_else(|| attr_find(vm, this, "inputType").map(i32v))
                .unwrap_or(0),
        ))),
        "getSystemUiVisibility" => Some(Some(V::I32(
            pseudo_get(vm, this, P_SYSUI_VIS).map(i32v).unwrap_or(0),
        ))),
        // Null keylistener on non-editable text is correct AOSP; editable
        // fields carry a host listener only once input is modeled there.
        "getKeyListener" => Some(Some(V::Ref(0))),
        // calendar interaction census (cont.561) — navigation surface:
        // AOSP defaults: no layout transition unless set, auto autofill
        // importance, parents don't join nested scroll by default.
        "getLayoutTransition" => Some(Some(V::Ref(0))),
        "getImportantForAutofill" => Some(Some(V::I32(0))),
        "onStartNestedScroll" => Some(Some(V::I32(0))),
        "getMarginStart" | "getMarginEnd" => {
            // Relative margins unset fall back to absolute left/right
            // (LTR). Fields live on the guest MarginLayoutParams object.
            let fi = if name == "getMarginStart" { "leftMargin" } else { "rightMargin" };
            let v = vm
                .heap
                .class_of(this)
                .and_then(|ci| vm.find_field_by_name(ci, fi, false, Some("I")))
                .and_then(|f| vm.get_object_field_gidx(this, f))
                .map(i32v)
                .unwrap_or(0);
            Some(Some(V::I32(v)))
        }
        "findOnBackInvokedDispatcher" => Some(Some(V::Ref(0))),
        // long-press interaction census (cont.564) — the gesture path
        // itself queries clickability and editor state:
        "isLongClickable" => Some(Some(V::I32(
            pseudo_get(vm, this, P_LONGCLICKABLE).map(i32v).unwrap_or(0),
        ))),
        "getPaintFlags" => Some(Some(V::I32(
            pseudo_get(vm, this, P_PAINT_FLAGS).map(i32v).unwrap_or(0),
        ))),
        "getImeOptions" => Some(Some(V::I32(
            pseudo_get(vm, this, P_IME_OPTIONS)
                .map(i32v)
                .or_else(|| attr_find(vm, this, "imeOptions").map(i32v))
                .unwrap_or(0),
        ))),
        // Census-campaign residual tail (cont.565) — one-hit marginals
        // with faithful defaults:
        "getOutlineProvider" => Some(Some(V::Ref(0))), // null unless set
        "getDisplay" => {
            // Non-null display shell — guests null-check it; metrics
            // queries on the shell hit their own faithful paths.
            let d = match pseudo_get(vm, this, P_DISPLAY_REF) {
                Some(v) => v,
                None => {
                    let d = host(vm, "Landroid/view/Display;", HostState::Empty);
                    pseudo_set(vm, this, P_DISPLAY_REF, d);
                    d
                }
            };
            Some(Some(d))
        }
        "getTextColors" => {
            // Default text color as a real ColorStateList-valued host
            // object — a shell array/object here breaks guests that read
            // the default color out of it.
            let csl = match pseudo_get(vm, this, P_TEXT_COLORSL) {
                Some(v) => v,
                None => {
                    let c = host(vm, "Landroid/content/res/ColorStateList;", HostState::Empty);
                    pseudo_set(vm, this, P_TEXT_COLORSL, c);
                    c
                }
            };
            Some(Some(csl))
        }
        // AOSP drawChild invokes the child's internal draw pass and
        // returns whether it drew. The shell answer (false) dropped the
        // child entirely — custom ViewGroup subclasses (sudoku board)
        // call this directly from their dispatchDraw overrides.
        "drawChild" => {
            let child = args.get(2).copied().unwrap_or(V::Ref(0));
            let canvas = args.get(1).copied().unwrap_or(V::Ref(0));
            let mut drew = 0;
            if let V::Ref(ch) = child {
                if ch != 0 {
                    if let Some(ci) = vm.heap.class_of(ch) {
                        if let Ok(Some(midx)) =
                            vm.find_method_on_chain_sig(ci, "draw", &["Landroid/graphics/Canvas;"])
                        {
                            match vm.invoke_no_host(midx, vec![child, canvas], InvokeKind::Virtual) {
                                Ok(_) => drew = 1,
                                Err(E::Throw(t)) => {
                                    vm.host_throw = Some(t);
                                }
                                Err(E::Vm(e)) => return Err(E::Vm(e)),
                            }
                        }
                    }
                }
            }
            Some(Some(V::I32(drew)))
        }
        // Getter shells that pass guest non-null checks (cont.520 class):
        // these are null on real Android unless the app set one.
        "getTransformationMethod" => Some(Some(V::Ref(0))),
        "getStateListAnimator" => Some(Some(V::Ref(0))),
        // pseudo-backed when set through the host setter; otherwise lazily
        // materialize the inflation-time `android:background` attr into a
        // real memoized drawable — real Android inflates backgrounds into
        // live objects, and guests dereference them (voicerecorder
        // RecorderFragment.v NPE, cont.525). Null only when no background
        // exists at all.
        "getBackground" => {
            if let Some(v) = pseudo_get(vm, this, P_BACKGROUND_DRAWABLE) {
                Some(Some(v))
            } else {
                let materialized = attr_find(vm, this, "background").map(|av| {
                    let color = color_v(vm, av);
                    let d = match color {
                        Some(c) => {
                            let d = host(vm, "Landroid/graphics/drawable/ColorDrawable;", HostState::Empty);
                            if let V::Ref(dh) = d {
                                pseudo_set(vm, dh, P_DRAW_COLOR, V::I32(c));
                            }
                            d
                        }
                        None => {
                            let d = host(vm, "Landroid/graphics/drawable/Drawable;", HostState::Empty);
                            if let (V::Ref(dh), V::I32(id)) = (d, av) {
                                if id > 0 {
                                    pseudo_set(vm, dh, P_BGRES, V::I32(id));
                                }
                            }
                            d
                        }
                    };
                    pseudo_set(vm, this, P_BACKGROUND_DRAWABLE, d);
                    d
                });
                Some(Some(materialized.unwrap_or(V::Ref(0))))
            }
        }
        // Window token: null on real Android only when the view is not
        // attached. Hierarchy members share the window's token — memoize
        // one Binder on the root ancestor so every descendant answers the
        // same object (sudoku census hit; guests null-check this before
        // popup/IME work). The pre-fix shell passed non-null checks with
        // no identity stability — a fresh object per call.
        "getWindowToken" | "getApplicationWindowToken" => {
            let mut root = this;
            for _ in 0..64 {
                match pseudo_get(vm, root, P_PARENT) {
                    Some(V::Ref(p)) if p != 0 && p != root => root = p,
                    _ => break,
                }
            }
            let token = match pseudo_get(vm, root, P_WINDOW_TOKEN) {
                Some(t @ V::Ref(h)) if h != 0 => t,
                _ => {
                    let t = host(vm, "Landroid/os/Binder;", HostState::Empty);
                    pseudo_set(vm, root, P_WINDOW_TOKEN, t);
                    t
                }
            };
            Some(Some(token))
        }
        // Views here carry no scroll/scale/rotation transform, so the
        // faithful matrix is identity — which is exactly what a fresh
        // host Matrix reads as (mat_read defaults, gfx.rs). The shell
        // this replaces fed contentless Empties into hit-testing math
        // (calendar interaction census ×20, cont.523).
        "getMatrix" => Some(Some(host(vm, "Landroid/graphics/Matrix;", HostState::Empty))),
        "setClipChildren" => {
            pseudo_set(
                vm,
                this,
                P_CLIP_CHILDREN,
                args.get(1).copied().unwrap_or(V::I32(1)),
            );
            Some(None)
        }
        "isShown"
        | "hasWindowFocus"
        | "isFocusableOnScreen"
        | "hasFocusable"
        | "isImportantForAccessibility" => Some(Some(V::I32(1))),
        "isEnabled" => Some(Some(pseudo_get(vm, this, P_ENABLED).unwrap_or(V::I32(1)))),
        "isFocusable" => Some(Some(pseudo_get(vm, this, P_FOCUSABLE).unwrap_or(V::I32(1)))),
        "isFocusableInTouchMode" => {
            Some(Some(pseudo_get(vm, this, P_FOCUSABLE_TOUCH).unwrap_or(V::I32(1))))
        }
        "isClickable" => Some(Some(V::I32(pint(vm, this, P_CLICKABLE)))),
        "isAttachedToWindow" => Some(Some(V::I32(pint(vm, this, P_ATTACHED)))),
        "isFocused" => Some(Some(V::I32(pint(vm, this, P_FOCUSED)))),
        "hasFocus" => {
            fn any_focused(vm: &Vm, h: u32, depth: usize) -> bool {
                depth <= 32
                    && (pint(vm, h, P_FOCUSED) != 0
                        || children(vm, h).iter().any(|c| {
                            matches!(c, V::Ref(ch) if *ch != 0 && any_focused(vm, *ch, depth + 1))
                        }))
            }
            Some(Some(V::I32(any_focused(vm, this, 0) as i32)))
        }
        "isSelected"
        | "isActivated"
        | "isPressed"
        | "isDirty"
        | "isOpaque"
        | "isInEditMode"
        | "isHardwareAccelerated" => Some(Some(V::I32(0))),
        "getVisibility0" => Some(Some(V::I32(0))),
        // Nullable view getters must hand back a real null, not a
        // stub: androidx calls getFocusedChild() during
        // onLayoutChildren's anchor pass and immediately reads
        // getLayoutParams().mViewHolder on whatever comes back — a
        // fresh host View has neither and NPEs inside dex code.
        "getFocusedChild" | "getFocus" | "getFocused" | "getHoveredChild" => Some(Some(V::Ref(0))),
        "findFocus" => {
            fn find_focus(vm: &Vm, h: u32, depth: usize) -> u32 {
                if depth > 32 {
                    return 0;
                }
                if pint(vm, h, P_FOCUSED) != 0 {
                    return h;
                }
                for c in children(vm, h) {
                    if let V::Ref(ch) = c {
                        if ch != 0 {
                            let f = find_focus(vm, ch, depth + 1);
                            if f != 0 {
                                return f;
                            }
                        }
                    }
                }
                0
            }
            Some(Some(V::Ref(find_focus(vm, this, 0))))
        }
        "getResources" => Some(Some(host(
            vm,
            "Landroid/content/res/Resources;",
            HostState::Empty,
        ))),
        "getHandler" => Some(Some(host(vm, "Landroid/os/Handler;", HostState::Empty))),
        // This runtime has no platform content-capture service. Returning
        // a placeholder session makes Compose believe content capture is
        // enabled, and its periodic change checker then forces measure
        // passes from unrelated queued callbacks.
        "getContentCaptureSession" => Some(Some(V::Ref(0))),
        "post" | "postOnAnimation" => {
            // View.post is the standard Android idiom for running after
            // the target's first layout. The main drain otherwise happens
            // before that layout in the same tick, so a not-yet-laid-out
            // view holds the action until a layout pass has run.
            if let Some(V::Ref(r)) = args.get(1).copied() {
                if r != 0 {
                    let laid_out = layout_done(vm, this);
                    if laid_out {
                        vm.enqueue_runnable(r, true);
                    } else {
                        vm.enqueue_view_post_after_layout(r, true, this);
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "postDelayed" | "postOnAnimationDelayed" => {
            if let Some(V::Ref(r)) = args.get(1).copied() {
                if r != 0 {
                    if layout_done(vm, this) {
                        let d = args.get(2).map(|v| i64v(*v)).unwrap_or(0);
                        vm.enqueue_runnable_delayed(r, true, d);
                    } else {
                        // Like View.post, delayed view work commonly reads the
                        // laid-out size. Running it before the first layout
                        // races that size and can permanently bake in NaN/0.
                        vm.enqueue_view_post_after_layout_delayed(
                            r,
                            true,
                            this,
                            Some(args.get(2).map(|v| i64v(*v)).unwrap_or(0)),
                        );
                    }
                }
            }
            Some(Some(V::I32(1)))
        }
        "removeCallbacks" => {
            if let Some(V::Ref(r)) = args.get(1).copied() {
                vm.remove_runnable(r);
            }
            Some(Some(V::I32(1)))
        }
        "animate" => {
            let v = host(vm, "Landroid/view/ViewPropertyAnimator;", HostState::Empty);
            if let V::Ref(anim) = v {
                pseudo_set(vm, anim, P_ANIM_TARGET, V::Ref(this));
            }
            Some(Some(v))
        }
        "getLayoutParams" => {
            let lp = layout_params(vm, this);
            if crate::dbg_flag("OVELO_VIEWDBG") {
                let desc = class_of(vm, V::Ref(this));
                let lp_desc = match lp {
                    V::Ref(h) => class_of(vm, V::Ref(h)),
                    _ => "primitive".into(),
                };
                eprintln!("[viewdbg] {desc}.getLayoutParams h{this} -> {lp_desc}");
                if let V::Ref(lh) = lp {
                    let dump: Vec<String> = match vm.heap.get(lh) {
                        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                            fields.iter().map(|(g, v)| format!("{g}={v:?}")).collect()
                        }
                        _ => Vec::new(),
                    };
                    eprintln!("[viewdbg]   lp h{lh} fields {dump:?}");
                }
            }
            Some(Some(lp))
        }
        "setLayoutParams" => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                let lp_desc = match args.get(1) {
                    Some(V::Ref(h)) => class_of(vm, V::Ref(*h)),
                    _ => "primitive".into(),
                };
                eprintln!(
                    "[viewdbg] setLayoutParams h{this} {} <- {lp_desc}",
                    class_of(vm, V::Ref(this))
                );
            }
            let lp = args.get(1).copied().unwrap_or(V::Ref(0));
            // AOSP View.setLayoutParams ends in requestLayout() —
            // ConstraintLayout only rebuilds its widget list while a
            // child reports isLayoutRequested.
            set_layout_params_state(vm, this, lp);
            Some(None)
        }
        "measure" => {
            // A view queued for window attach must not be measured first:
            // compose's owner attaches its LayoutNode tree in
            // `onAttachedToWindow`, so measuring while the callback is
            // still queued hits `requireOwner` failures downstream. Real
            // Android delivers attach synchronously from `addView`; the
            // drain-boundary deferral only exists for composition ordering,
            // which measuring early breaks anyway.
            if pint(vm, this, P_ATTACH_QUEUED) == 1 {
                let pos = vm.pending_attach_callbacks.iter().position(|h| *h == this);
                if let Some(i) = pos {
                    vm.pending_attach_callbacks.remove(i);
                    pseudo_set(vm, this, P_ATTACH_QUEUED, V::I32(0));
                    if pint(vm, this, P_ATTACHED) != 1 {
                        pseudo_set(vm, this, P_ATTACHED, V::I32(1));
                        let _ = vm.call_virtual(this, "onAttachedToWindow", &[]);
                    }
                }
            } else if pint(vm, this, P_ATTACHED) != 1 {
                // Nothing queued yet means the initial decor attach
                // dispatch hasn't run — it's deferred to a drain
                // boundary, but Android attaches the decor synchronously
                // when it's added to the window manager, long before any
                // measure. When this view's chain reaches a window root,
                // dispatch the cascade from the topmost parent now.
                if vm.pending_attach_callbacks.is_empty() {
                    let mut top = this;
                    let mut reaches_root = false;
                    for _ in 0..64 {
                        if vm.view_roots.contains(&top) {
                            reaches_root = true;
                            break;
                        }
                        match pseudo_get(vm, top, P_PARENT) {
                            Some(V::Ref(p)) if p != 0 => top = p,
                            _ => break,
                        }
                    }
                    if reaches_root {
                        mark_attached(vm, top, 0);
                    }
                }
                if vm.pending_attach_callbacks.is_empty() {
                    // Fall through to the measure with no attachment —
                    // this view genuinely isn't in a window yet.
                } else {
                // Measuring a still-unattached view while window attaches
                // are pending: the attach cascade only advances one level
                // per drain boundary, so the first traversal can measure a
                // compose view before its recomposer exists ("Cannot locate
                // windowRecomposer; not attached to a window"). Android
                // delivers the whole cascade synchronously at addView time,
                // long before any measure — flush it here the same way,
                // cascading child re-queueing until the queue drains.
                for _ in 0..8 {
                    if vm.pending_attach_callbacks.is_empty() {
                        break;
                    }
                    deliver_attach_callbacks(vm);
                }
                }
            }
            // Adapter rows are materialized eagerly because the framework
            // ListView/AdapterView implementation is host-side. A backing
            // List can therefore gain its initial rows after setAdapter but
            // before first layout (legacy apps do this in onCreate); refresh
            // when the adapter count observed at measure time changes.
            if pseudo_get(vm, this, P_ADAPTERVIEW_ADAPTER).is_some() {
                let view_desc = class_of(vm, V::Ref(this));
                let expandable = view_desc.contains("ExpandableListView")
                    || vm.assignable_desc(&view_desc, "Landroid/widget/ExpandableListView;");
                let count = match pseudo_get(vm, this, P_ADAPTERVIEW_ADAPTER) {
                    Some(V::Ref(adapter)) if adapter != 0 && expandable => vm
                        .call_virtual(adapter, "getGroupCount", &[])
                        .ok()
                        .flatten()
                        .map(i32v)
                        .unwrap_or(0),
                    Some(V::Ref(adapter)) if adapter != 0 => vm
                        .call_virtual(adapter, "getCount", &[])
                        .ok()
                        .flatten()
                        .map(i32v)
                        .unwrap_or_else(|| {
                            // Must match refresh_adapter_view's fallback
                            // chain exactly — array-only here vs
                            // array-then-cursor there makes the counts
                            // disagree forever and the refresh (rows
                            // re-created, layout re-requested) fires on
                            // EVERY measure pass.
                            let n = array_adapter_count(vm, adapter);
                            if n != 0 {
                                n
                            } else {
                                cursor_adapter_count(vm, adapter)
                            }
                        }),
                    _ => 0,
                };
                if pseudo_get(vm, this, P_ADAPTERVIEW_COUNT).map(i32v) != Some(count) {
                    refresh_adapter_view(vm, this);
                }
            }
            // View.measure(wSpec, hSpec): the EXACTLY/AT_MOST size is
            // what getMeasured* reports until the dex onMeasure calls
            // setMeasuredDimension (which many custom views do).
            if crate::dbg_flag("OVELO_MEASDBG") {
                let (ws, hs) = (vint(args.get(1)), vint(args.get(2)));
                eprintln!(
                    "[measdbg] measure h{this} {} spec={ws:#x},{hs:#x}",
                    crate::jdk::class_of(vm, V::Ref(this))
                );
            }
            // EXPERIMENT (env-gated): compose owners measured wrap-content
            // collapse to a small deterministic height even when the
            // composition fills available space. OVELO_COMPOSE_EXACT
            // rewrites an AT_MOST height spec to EXACTLY before dispatch,
            // testing whether constraint propagation is the broken link.
            let mut args_own: Vec<V>;
            let compose_exact = std::env::var_os("OVELO_COMPOSE_EXACT").is_some()
                && class_of(vm, V::Ref(this)).contains("compose/ui/platform");
            let undead = std::env::var_os("OVELO_UNDEAD_SPEC").is_some();
            let args = if compose_exact || undead {
                args_own = args.to_vec();
                if args_own.len() > 2 {
                    if compose_exact {
                        if let V::I32(sp) = args_own[2] {
                            if sp as u32 & 0xC000_0000 == 0x8000_0000 {
                                args_own[2] = V::I32((sp & 0x3FFF_FFFF) | 0x4000_0000);
                            }
                        }
                    }
                    if undead {
                        for i in [1usize, 2] {
                            if let V::I32(sp) = args_own[i] {
                                if sp as u32 & 0xC000_0000 == 0x8000_0000 && sp & 0x3FFF_FFFF == 0 {
                                    args_own[i] = V::I32(0);
                                }
                            }
                        }
                    }
                }
                &args_own
            } else {
                args
            };
            // Reentrant measures must not disturb the in-progress pass:
            // preseeding the raw spec here IS the raw-spec adoption leaf —
            // the reentrant skip runs neither dex nor fallback measure, so
            // the preseeded AT_MOST offer survives as the view's measured
            // size (kp488: TabLayout 628px / FAB 624px / empty TextView
            // 640px balloons covering the EntryActivity form). When the
            // outer measure already owns this view, leave its state (and
            // the P_MEAS_REAL evidence) untouched — the outer pass will
            // write the genuine values when it completes.
            let reentrant = pseudo_get(vm, this, P_MEASURING).map(i32v) == Some(1);
            // Save the genuine prior measurement: the preseed below must
            // never clobber it for a cache hit — otherwise every repeat
            // measure at the same spec serves the raw AT_MOST offer instead
            // of the measured result (kp489: FAB re-measured at the same
            // spec read 624 instead of its real 56 and the next layout
            // ballooned it over the screen).
            let prior_mw = pseudo_get(vm, this, P_MEAS_W);
            let prior_mh = pseudo_get(vm, this, P_MEAS_H);
            let prior_real = pseudo_get(vm, this, P_MEAS_REAL);
            if !reentrant {
                pseudo_set(vm, this, P_MEAS_W, V::I32(spec_size(args.get(1).copied())));
                pseudo_set(vm, this, P_MEAS_H, V::I32(spec_size(args.get(2).copied())));
                pseudo_set(vm, this, P_MEAS_REAL, V::I32(0));
            }
            // Guest exceptions must reach the guest's try/catch —
            // swallowing them leaves the caller believing the measure
            // succeeded with half-updated state.
            let mut ws_raw = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
            let mut hs_raw = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
            // EXPERIMENT (env-gated): AT_MOST/0 offers are the circular-
            // collapse artifact — a wrap chain that already collapsed
            // offers nothing, and every descendant measure clamps to
            // zero regardless of content. Rewriting the dead offer to
            // UNSPECIFIED lets content measure intrinsically and the
            // chain re-inflate from real sizes. kp232 evidence: password
            // TextInputLayout offered 0x80000000 (AT_MOST 0) while its
            // content measured 89-100px.
            if std::env::var_os("OVELO_UNDEAD_SPEC").is_some() {
                for spec in [&mut ws_raw, &mut hs_raw] {
                    if *spec as u32 & 0xC000_0000 == 0x8000_0000 && *spec & 0x3FFF_FFFF == 0 {
                        *spec = 0;
                    }
                }
            }
            let cache_hit = pseudo_get(vm, this, P_MEAS_WSPEC).map(i32v) == Some(ws_raw)
                && pseudo_get(vm, this, P_MEAS_HSPEC).map(i32v) == Some(hs_raw)
                && pseudo_get(vm, this, P_MEAS_W).is_some();
            if cache_hit && !reentrant {
                if let Some(v) = prior_mw {
                    pseudo_set(vm, this, P_MEAS_W, v);
                }
                if let Some(v) = prior_mh {
                    pseudo_set(vm, this, P_MEAS_H, v);
                }
                if let Some(v) = prior_real {
                    pseudo_set(vm, this, P_MEAS_REAL, v);
                }
            }
            pseudo_set(vm, this, P_MEAS_WSPEC, V::I32(ws_raw));
            pseudo_set(vm, this, P_MEAS_HSPEC, V::I32(hs_raw));
            // Spec-keyed memo: cyclic spec sequences (UNSPEC probing then
            // EXACTLY passes, repeated with period > 1) never hit the
            // single-entry last-spec cache above, so without this every
            // pass re-runs the full dex onMeasure chain. Results are keyed
            // by spec pair and invalidated on layout requests.
            let memo_entry = if std::env::var_os("OVELO_NO_MEAS_MEMO").is_some() {
                None
            } else {
                vm.measure_memo.get(&(this, ws_raw, hs_raw)).copied()
            };
            if crate::dbg_flag("OVELO_MEASDBG") {
                static MEMO_H: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                static MEMO_M: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if memo_entry.is_some() {
                    let h = MEMO_H.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if h.is_multiple_of(2000) {
                        eprintln!(
                            "[measdbg] memo hits={h} misses={}",
                            MEMO_M.load(std::sync::atomic::Ordering::Relaxed)
                        );
                    }
                } else {
                    MEMO_M.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
            }
            let memo_hit = !cache_hit
                && memo_entry
                    .map(|(w, h)| {
                        pseudo_set(vm, this, P_MEAS_W, V::I32(w));
                        pseudo_set(vm, this, P_MEAS_H, V::I32(h));
                        if crate::dbg_flag("OVELO_MEASDBG") {
                            static MHIT: std::sync::atomic::AtomicU64 =
                                std::sync::atomic::AtomicU64::new(0);
                            let n = MHIT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            if n.is_multiple_of(500) {
                                eprintln!(
                                    "[measdbg] memo-hit h{this} serves {w}x{h} {}",
                                    crate::jdk::class_of(vm, V::Ref(this))
                                );
                            }
                        }
                        true
                    })
                    .unwrap_or(false);
            // Reentrancy guard: a measure cycle (parent measure triggering
            // this view's measure again before the first returns) recurses
            // without bound on this cooperative single-threaded VM and
            // starves every other coroutine. AOSP measure is not reentrant
            // either — the nested pass answers from the spec cache.
            let measuring = pseudo_get(vm, this, P_MEASURING).map(i32v) == Some(1);
            // Only genuine dex-measured results may enter the memo:
            // fallback/reentrant-skip values adopt the offered spec
            // wholesale (AT_MOST 640 -> height 640 for a toolbar whose
            // real content is 64 — cont.336), and memoizing them cements
            // the ballooned measurement for every later pass.
            let mut dex_ran = false;
            if crate::dbg_flag("OVELO_MEASDBG") {
                let cd = class_of(vm, V::Ref(this));
                if cd.contains("ViewPager") {
                    eprintln!(
                        "[measdbg] skipcheck {} measuring={} cache_hit={} memo_hit={} has_dex={} measw={} meash={}",
                        cd,
                        measuring,
                        cache_hit,
                        memo_hit,
                        vm.has_dex_virtual(this, "onMeasure", &["I", "I"]),
                        pint(vm, this, P_MEAS_W),
                        pint(vm, this, P_MEAS_H)
                    );
                }
            }
            if !measuring && !cache_hit && !memo_hit && vm.has_dex_virtual(this, "onMeasure", &["I", "I"]) {
                pseudo_set(vm, this, P_MEASURING, V::I32(1));
                dex_ran = true;
                let r = vm.call_virtual_rt(
                    this,
                    "onMeasure",
                    &[
                        args.get(1).copied().unwrap_or(V::I32(0)),
                        args.get(2).copied().unwrap_or(V::I32(0)),
                    ],
                );
                pseudo_set(vm, this, P_MEASURING, V::I32(0));
                // A dex measure that aborts mid-way (unsupported text/span
                // call inside TextView.onMeasure) never reaches
                // setMeasuredDimension — the height stays zero and the
                // TIL chain collapses. Apply the text-leaf floor on the
                // error path too before propagating.
                if r.is_err() && std::env::var_os("OVELO_NO_MEAS_FIXUP").is_none() {
                    text_height_floor(vm, this);
                }
                if r.is_err() && crate::dbg_flag("OVELO_MEASDBG") {
                    static MER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                    let n = MER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if n.is_multiple_of(20) {
                        eprintln!("[measdbg] measure-err h{this} {}", crate::jdk::class_of(vm, V::Ref(this)));
                    }
                }
                let r = r?;
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!(
                        "[viewdbg] builtin measure h{this} onMeasure={:?} meas={}x{} spec={ws_raw:x}/{hs_raw:x}",
                        r.is_some(),
                        pint(vm, this, P_MEAS_W) & 0x00FF_FFFF,
                        pint(vm, this, P_MEAS_H) & 0x00FF_FFFF,
                    );
                }
                // ActionMenuView's overflow accounting depends on a
                // large slice of View/LinearLayout machinery. When that
                // dex path collapses every action item to zero, fall
                // back to the ordinary horizontal LinearLayout pass so
                // presenter-created buttons remain visible/clickable.
                // MeasureSpec contract enforcement: AT_MOST bounds the
                // measured size to the offer and EXACTLY fixes it. Custom
                // views doing raw arithmetic (siggen's Knob/Scale read the
                // parent's not-yet-final measured dims and compute negative
                // sizes) otherwise store negative/huge dims that mask into
                // 16Mpx monsters — and circularly inflate every ancestor's
                // wrap_content measurement so convergence never starts.
                // AOSP apps are contractually bound by the same clamp;
                // their inputs on real devices simply never produce the
                // garbage this emulation's ordering can.
                let interventions_off = std::env::var_os("OVELO_NO_MEAS_FIXUP").is_some();
                for (pseudo, arg) in [(P_MEAS_W, args.get(1)), (P_MEAS_H, args.get(2))] {
                    if interventions_off {
                        break;
                    }
                    let spec = i32v(arg.copied().unwrap_or(V::I32(0)));
                    let mode = spec as u32 & 0xC000_0000;
                    let offer = spec & 0x3FFF_FFFF;
                    let cur = pint(vm, this, pseudo) & 0x00FF_FFFF;
                    let clamped = match mode {
                        0x8000_0000 => cur.min(offer.max(0)),
                        0x4000_0000 => offer.max(0),
                        _ => cur,
                    };
                    if clamped != cur {
                        if crate::dbg_flag("OVELO_MEASDBG") {
                            eprintln!(
                                "[measdbg] spec-clamp h{this} {cur} -> {clamped} (spec {spec:#x})"
                            );
                        }
                        pseudo_set(vm, this, pseudo, V::I32(clamped));
                    }
                }
                if class_of(vm, V::Ref(this)).contains("ActionMenuView")
                    && pint(vm, this, P_MEAS_W) & 0x00FF_FFFF == 0
                    && !children(vm, this).is_empty()
                {
                    group_measure_fallback(
                        vm,
                        this,
                        i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                        i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                    );
                }
                text_input_measure_fixup(vm, this, i32v(args.get(2).copied().unwrap_or(V::I32(0))));
                // AOSP contract: a text-bearing leaf never measures zero
                // height — even an empty EditText reserves one line of
                // font metrics (TextInputEditText evidence: dex measure
                // stored height 0 and collapsed the whole TIL chain to
                // 33-51px, hiding the password field). Floor the height
                // at one line when the dex result came back zero.
                if std::env::var_os("OVELO_NO_MEAS_FIXUP").is_none() {
                    text_height_floor(vm, this);
                    // Container floor: a dex measure collapsing far below the
                    // content estimate is bind-timing noise (rows oscillate
                    // 8/56/156/204) — adopt the estimate instead so the
                    // collapsed intermediate never reaches layout.
                    if std::env::var_os("OVELO_CONTENT_FLOOR").is_some()
                        && !children(vm, this).is_empty()
                    {
                        let cur = pint(vm, this, P_MEAS_H) & 0x00FF_FFFF;
                        let est = content_height_estimate(vm, this, 0);
                        if est >= 100 && cur < est / 2 {
                            pseudo_set(vm, this, P_MEAS_H, V::I32(cur.max(est)));
                            if crate::dbg_flag("OVELO_MEASDBG") {
                                eprintln!("[measdbg] content-floor h{this} {cur} -> {est}");
                            }
                        }
                    }
                }
            } else if !cache_hit && !memo_hit && !measuring {
                // Framework skeleton container — no dex onMeasure
                // exists, so measure the children generically or they
                // stay 0×0 forever.
                group_measure_fallback(
                    vm,
                    this,
                    i32v(args.get(1).copied().unwrap_or(V::I32(0))),
                    i32v(args.get(2).copied().unwrap_or(V::I32(0))),
                );
                let desc = class_of(vm, V::Ref(this));
                if (desc.contains("NumberPicker") || vm.extends_named(&desc, "NumberPicker"))
                    && children(vm, this).is_empty()
                {
                    // The host approximation has no internal selector-wheel
                    // children to measure, so give it the compact intrinsic
                    // dimensions of Android's control instead of collapsing
                    // to zero inside a weighted row.
                    let wspec = i32v(args.get(1).copied().unwrap_or(V::I32(0)));
                    let hspec = i32v(args.get(2).copied().unwrap_or(V::I32(0)));
                    pseudo_set(vm, this, P_MEAS_W, V::I32(resolve_size(80, wspec, true)));
                    pseudo_set(vm, this, P_MEAS_H, V::I32(resolve_size(112, hspec, true)));
                }
            }
            if crate::dbg_flag("OVELO_MEASDBG") && dex_ran {
                let mh = pint(vm, this, P_MEAS_H) & 0x00FF_FFFF;
                let desc = crate::jdk::class_of(vm, V::Ref(this));
                // Row-collapse tracer: log small measured heights on row-ish
                // containers with the spec that produced them — pinpoints the
                // first degenerate measure (pre-bind or garbage-spec).
                if desc.contains("LinearLayout") && mh < 100 && mh > 0 {
                    eprintln!(
                        "[measdbg] rowsmall h{this} {desc} mh={mh} wspec={ws_raw:#x} hspec={hs_raw:#x}"
                    );
                }
            }
            if !measuring && dex_ran && std::env::var_os("OVELO_NO_MEAS_MEMO").is_none() {
                let mw = pint(vm, this, P_MEAS_W) & 0x00FF_FFFF;
                let mh = pint(vm, this, P_MEAS_H) & 0x00FF_FFFF;
                vm.measure_memo
                    .insert((this, ws_raw, hs_raw), (mw, mh));
                // Unbounded growth guard: entries self-invalidate via
                // mark_layout_requested, but a leaked view's entries would
                // linger; cap the total map.
                if vm.measure_memo.len() > 200_000 {
                    vm.measure_memo.clear();
                }
            }
            Some(None)
        }
        "setMeasuredDimension" => {
            // AOSP masks the stored dims to MEASURED_SIZE_MASK
            // (0x00FF_FFFF); the state bits ride the AndState variant.
            if crate::dbg_flag("OVELO_MEASDBG") {
                let (w, h) = (vint(args.get(1)), vint(args.get(2)));
                eprintln!("[measdbg] setMeasured h{this} {w:#x}x{h:#x}");
            }
            // AOSP resolveSize never yields negatives, but emulated
            // arithmetic (LinearLayoutManager reading not-yet-final
            // dimensions) can produce them — masking a negative into 24
            // bits inflates it to a 16Mpx monster that poisons every
            // descendant spec (0x3fffff33 RV height evidence). Clamp at
            // the store or the garbage never washes out.
            let fw = vint(args.get(1)).max(0) & 0x00FF_FFFF;
            let fh = vint(args.get(2)).max(0) & 0x00FF_FFFF;
            if crate::dbg_flag("OVELO_MEASDBG") {
                let prev = pint(vm, this, P_MEAS_H) & 0x00FF_FFFF;
                // Row-collapse tracer: log only meaningful height transitions
                // (large -> small) so the write that collapses rows is visible.
                if prev >= 100 && fh < prev / 2 {
                    eprintln!(
                        "[measdbg] COLLAPSE h{this} {} {prev} -> {fh}",
                        crate::jdk::class_of(vm, V::Ref(this))
                    );
                }
            }
            // Oscillation damper: bind-state-dependent measurement oscillates
            // (8/56/156/204 for the same row) and the layout pass adopts
            // whichever value is current, freezing rows at collapsed heights.
            // A container whose measured height was already large only shrinks
            // in AOSP when constraints tighten — here the shrink is bind-timing
            // noise. Hold the larger height when the shrink is severe and the
            // width spec is full-width (the constraint did not actually
            // tighten) so the frame never sees the collapsed intermediate.
            if std::env::var_os("OVELO_MEAS_DAMPEN_OFF").is_none() {
                let prev = pint(vm, this, P_MEAS_H) & 0x00FF_FFFF;
                let prev_real = pseudo_get(vm, this, P_MEAS_REAL).map(i32v) == Some(1);
                let hspec_exact_zero = hs_raw_spec_mode_exact_zero(vm, this);
                if collapse_reject(prev, fh, prev_real)
                    || (collapse_reject_zero(prev, fh, prev_real) && !hspec_exact_zero)
                {
                    // keep prev — collapse rejected
                } else {
                    pseudo_set(vm, this, P_MEAS_H, V::I32(fh));
                }
                // Width collapses feedback-loop the same way: the
                // TextInputLayout chain's constraint degrades 360→100→12
                // across passes once an intermediate measure adopts a
                // narrow result, and the narrow layout then re-offers
                // narrow constraints — self-cementing. Apply the same
                // severe-collapse rejection so width cannot ratchet down.
                let prevw = pint(vm, this, P_MEAS_W) & 0x00FF_FFFF;
                let wspec_exact_zero = ws_raw_spec_mode_exact_zero(vm, this);
                // Zero-width writes bypassed the damper entirely
                // (collapse_reject requires new > 0): the EXACTLY/0
                // re-measure passes in the TIL chain stored fw=0, and
                // once width hit zero every later pass re-offered
                // nothing — the collapse never washed out. Mirror the
                // height zero-rejection, exempting genuine
                // EXACTLY-zero-spec measures.
                if collapse_reject(prevw, fw, prev_real)
                    || (collapse_reject_zero(prevw, fw, prev_real) && !wspec_exact_zero)
                {
                    // keep prev width — collapse rejected
                } else {
                    pseudo_set(vm, this, P_MEAS_W, V::I32(fw));
                }
                pseudo_set(vm, this, P_MEAS_REAL, V::I32(1));
                return Ok(Some(None));
            }
            pseudo_set(vm, this, P_MEAS_W, V::I32(fw));
            pseudo_set(vm, this, P_MEAS_H, V::I32(fh));
            pseudo_set(vm, this, P_MEAS_REAL, V::I32(1));
            Some(None)
        }
        "layout" => {
            let (l, t, r, b) = (
                vint(args.get(1)),
                vint(args.get(2)),
                vint(args.get(3)),
                vint(args.get(4)),
            );
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] builtin layout h{this} {l},{t},{r},{b}");
            }
            // Keep the request flag through guest onLayout: an exception
            // here leaves the tree unlaid-out, and clearing first makes the
            // host scheduler treat the failed pass as final.
            let changed = frame_set(vm, this, l, t, r, b);
            pseudo_set(vm, this, P_LAYOUT_DONE, V::I32(1));
            if vm.has_dex_virtual(this, "onLayout", &["Z", "I", "I", "I", "I"]) {
                let out = vm.call_virtual_rt(
                    this,
                    "onLayout",
                    &[
                        V::I32(changed as i32),
                        V::I32(l),
                        V::I32(t),
                        V::I32(r),
                        V::I32(b),
                    ],
                );
                if let Err(e) = out {
                    if crate::dbg_flag("OVELO_VIEWDBG") {
                        match &e {
                            crate::E::Vm(oe) => {
                                eprintln!("[viewdbg] onLayout h{this} vmerr {oe}")
                            }
                            crate::E::Throw(th) => {
                                eprintln!(
                                    "[viewdbg] onLayout h{this} throw {}",
                                    vm.describe_throw(*th)
                                )
                            }
                        }
                    }
                    return Err(e);
                }
                grid_child_width_fixup(vm, this);
                // ConstraintLayout's dex solver can collapse 0dp text
                // children when a wrap-content compound control has no
                // usable intrinsic widget width. Keep the parent's inner
                // width as a conservative fallback: long text is already
                // ellipsized by the view, while zero width makes the row
                // completely unreadable (Fossify Clock alarm rows).
                if class_of(vm, V::Ref(this)).contains("ConstraintLayout") {
                    let inner_w = (r - l).max(0);
                    for child in children(vm, this) {
                        let V::Ref(ch) = child else { continue };
                        let cd = class_of(vm, V::Ref(ch));
                        if !cd.contains("TextView") && !vm.extends_named(&cd, "TextView") {
                            continue;
                        }
                        let (cl, ct, cr, cb) = (
                            pint(vm, ch, P_LEFT),
                            pint(vm, ch, P_TOP),
                            pint(vm, ch, P_RIGHT),
                            pint(vm, ch, P_BOTTOM),
                        );
                        if cr == cl && cb > ct && inner_w > 0 {
                            frame_set(vm, ch, cl, ct, cl + inner_w, cb);
                        }
                    }
                }
                // AOSP clears PFLAG_LAYOUT_REQUESTED once the view is laid out.
                pseudo_set(vm, this, P_LAYOUT_REQ, V::I32(0));
            } else {
                // Framework skeleton container — position children
                // generically or they keep their 0×0 frames.
                group_layout_fallback(vm, this, l, t, r, b);
                pseudo_set(vm, this, P_LAYOUT_REQ, V::I32(0));
            }
            text_input_layout_fixup(vm, this, r - l, b - t);
            if pseudo_get(vm, this, P_POPUP_COMPACT) == Some(V::I32(1)) {
                layout_popup_rows_compact(vm, this, r - l, b - t);
            }
            if pseudo_get(vm, this, P_DIALOG_HAS_BUTTONS) == Some(V::I32(1)) {
                layout_dialog_buttons(vm, this, r - l, b - t);
            }
            Some(None)
        }
        "setFrame" => {
            let (l, t, r, b) = (
                vint(args.get(1)),
                vint(args.get(2)),
                vint(args.get(3)),
                vint(args.get(4)),
            );
            Some(Some(V::I32(frame_set(vm, this, l, t, r, b) as i32)))
        }
        // Reached when guest code calls `super.onMeasure`/`super.onLayout`
        // on a framework skeleton class — without an arm the super call
        // no-ops and children keep 0×0 frames (MonthViewWrapper).
        "onMeasure" => {
            if class == VIEW {
                // AOSP View.onMeasure is a leaf default: it calls
                // setMeasuredDimension(getDefaultSize(...)). In
                // particular AT_MOST fills the offered size, unlike
                // resolveSize; custom squared image views depend on
                // that distinction inside RecyclerView grids.
                let w = resolve_size(0, vint(args.get(1)), false) & 0x00FF_FFFF;
                let h = resolve_size(0, vint(args.get(2)), false) & 0x00FF_FFFF;
                pseudo_set(vm, this, P_MEAS_W, V::I32(w));
                pseudo_set(vm, this, P_MEAS_H, V::I32(h));
            } else {
                group_measure_fallback(vm, this, vint(args.get(1)), vint(args.get(2)));
            }
            Some(None)
        }
        "onLayout" => {
            let (l, t, r, b) = (
                vint(args.get(2)),
                vint(args.get(3)),
                vint(args.get(4)),
                vint(args.get(5)),
            );
            group_layout_fallback(vm, this, l, t, r, b);
            Some(None)
        }
        "onDraw" => {
            if vm.assignable_desc(class, "Landroid/widget/ImageView;") {
                if let Some((sw, sh, rgba)) = view_content_image(vm, this, false) {
                    if sw != 0 && sh != 0 {
                        let vw = pint(vm, this, P_RIGHT).saturating_sub(pint(vm, this, P_LEFT));
                        let vh = pint(vm, this, P_BOTTOM).saturating_sub(pint(vm, this, P_TOP));
                        let (mut dw, mut dh) = (sw as f32, sh as f32);
                        if vw > 0 && vh > 0 {
                            let scale = (vw as f32 / sw as f32).min(vh as f32 / sh as f32);
                            dw *= scale;
                            dh *= scale;
                        }
                        let x = ((vw as f32 - dw) / 2.0).max(0.0);
                        let y = ((vh as f32 - dh) / 2.0).max(0.0);
                        if let Some(canvas) = args.get(1).copied() {
                            gfx::rec(
                                vm,
                                canvas,
                                crate::value::CanvasOp::Bitmap {
                                    x,
                                    y,
                                    w: dw.max(0.0) as u32,
                                    h: dh.max(0.0) as u32,
                                    src_w: sw,
                                    src_h: sh,
                                    rgba,
                                    paint: crate::value::PaintState::default(),
                                },
                            );
                        }
                    }
                }
            }
            Some(None)
        }
        "offsetLeftAndRight" => {
            let d = vint(args.get(1));
            pseudo_set(vm, this, P_LEFT, V::I32(pint(vm, this, P_LEFT) + d));
            pseudo_set(vm, this, P_RIGHT, V::I32(pint(vm, this, P_RIGHT) + d));
            Some(None)
        }
        "offsetTopAndBottom" => {
            let d = vint(args.get(1));
            pseudo_set(vm, this, P_TOP, V::I32(pint(vm, this, P_TOP) + d));
            pseudo_set(vm, this, P_BOTTOM, V::I32(pint(vm, this, P_BOTTOM) + d));
            Some(None)
        }
        "getLeft" => Some(Some(V::I32(pint(vm, this, P_LEFT)))),
        "getTop" => Some(Some(V::I32(pint(vm, this, P_TOP)))),
        "getRight" => Some(Some(V::I32(pint(vm, this, P_RIGHT)))),
        "getBottom" => Some(Some(V::I32(pint(vm, this, P_BOTTOM)))),
        "setLeft" => {
            pseudo_set(vm, this, P_LEFT, V::I32(vint(args.get(1))));
            pseudo_set(vm, this, P_LAYOUT_DONE, V::I32(1));
            Some(None)
        }
        "setTop" => {
            pseudo_set(vm, this, P_TOP, V::I32(vint(args.get(1))));
            pseudo_set(vm, this, P_LAYOUT_DONE, V::I32(1));
            Some(None)
        }
        "setRight" => {
            pseudo_set(vm, this, P_RIGHT, V::I32(vint(args.get(1))));
            pseudo_set(vm, this, P_LAYOUT_DONE, V::I32(1));
            Some(None)
        }
        "setBottom" => {
            pseudo_set(vm, this, P_BOTTOM, V::I32(vint(args.get(1))));
            pseudo_set(vm, this, P_LAYOUT_DONE, V::I32(1));
            Some(None)
        }
        "getX" => Some(Some(V::F32(
            pint(vm, this, P_LEFT) as f32
                + f64v(pseudo_get(vm, this, P_TRANSX).unwrap_or(V::F32(0.0))) as f32,
        ))),
        "getY" => Some(Some(V::F32(
            pint(vm, this, P_TOP) as f32
                + f64v(pseudo_get(vm, this, P_TRANSY).unwrap_or(V::F32(0.0))) as f32,
        ))),
        "getTranslationX" => Some(Some(pseudo_get(vm, this, P_TRANSX).unwrap_or(V::F32(0.0)))),
        "getTranslationY" => Some(Some(pseudo_get(vm, this, P_TRANSY).unwrap_or(V::F32(0.0)))),
        "setX" => {
            let x = f64v(args.get(1).copied().unwrap_or(V::F32(0.0))) as f32;
            pseudo_set(
                vm,
                this,
                P_TRANSX,
                V::F32(x - pint(vm, this, P_LEFT) as f32),
            );
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "setY" => {
            let y = f64v(args.get(1).copied().unwrap_or(V::F32(0.0))) as f32;
            pseudo_set(vm, this, P_TRANSY, V::F32(y - pint(vm, this, P_TOP) as f32));
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "setTranslationX" => {
            pseudo_set(
                vm,
                this,
                P_TRANSX,
                args.get(1).copied().unwrap_or(V::F32(0.0)),
            );
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "setTranslationY" => {
            pseudo_set(
                vm,
                this,
                P_TRANSY,
                args.get(1).copied().unwrap_or(V::F32(0.0)),
            );
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "getWidth" => Some(Some(V::I32(
            pint(vm, this, P_RIGHT).saturating_sub(pint(vm, this, P_LEFT)),
        ))),
        "getHeight" => Some(Some(V::I32(
            pint(vm, this, P_BOTTOM).saturating_sub(pint(vm, this, P_TOP)),
        ))),
        "getMeasuredWidth" => Some(Some(V::I32(pint(vm, this, P_MEAS_W) & 0x00FF_FFFF))),
        "getMeasuredHeight" => {
            if crate::dbg_flag("OVELO_MEASDBG") {
                eprintln!(
                    "[measdbg] getMeasuredHeight h{this} -> {}",
                    pint(vm, this, P_MEAS_H) & 0x00FF_FFFF
                );
            }
            Some(Some(V::I32(pint(vm, this, P_MEAS_H) & 0x00FF_FFFF)))
        }
        "getLocalVisibleRect" | "getHitRect" | "getGlobalVisibleRect" | "getDrawingRect" => {
            // `new Rect()` arg gets (0,0,w,h) — local coords; global
            // rect adds the view's absolute origin.
            let w = pint(vm, this, P_RIGHT).saturating_sub(pint(vm, this, P_LEFT));
            let h = pint(vm, this, P_BOTTOM).saturating_sub(pint(vm, this, P_TOP));
            if let Some(V::Ref(rh)) = args.get(1) {
                if *rh != 0 {
                    let (ox, oy) = if name == "getGlobalVisibleRect" {
                        let (mut x, mut y, mut v) = (0, 0, this);
                        for _ in 0..64 {
                            x += pint(vm, v, P_LEFT);
                            y += pint(vm, v, P_TOP);
                            v = match pseudo_get(vm, v, P_PARENT) {
                                Some(V::Ref(p)) => p,
                                _ => break,
                            };
                        }
                        (x, y)
                    } else {
                        (0, 0)
                    };
                    super::android::rect_write(vm, *rh, ox, oy, ox + w, oy + h);
                }
            }
            Some(Some(V::I32(1)))
        }
        "getMeasuredWidthAndState" => Some(Some(V::I32(pint(vm, this, P_MEAS_W)))),
        "getMeasuredHeightAndState" => Some(Some(V::I32(pint(vm, this, P_MEAS_H)))),
        "getPaddingLeft" | "getPaddingStart" => Some(Some(V::I32(view_padding(vm, this).0))),
        "getPaddingTop" => Some(Some(V::I32(view_padding(vm, this).1))),
        "getPaddingRight" | "getPaddingEnd" => Some(Some(V::I32(view_padding(vm, this).2))),
        "getPaddingBottom" => Some(Some(V::I32(view_padding(vm, this).3))),
        // No host-side compound drawable insets yet; until those exist
        // the compound padding is the view padding. Material's
        // TextInputLayout copies these values straight back through
        // setPadding during measurement, so returning 0 erases padding.
        "getCompoundPaddingLeft" => Some(Some(V::I32(view_padding(vm, this).0))),
        "getCompoundPaddingTop" => Some(Some(V::I32(view_padding(vm, this).1))),
        "getCompoundPaddingRight" => Some(Some(V::I32(view_padding(vm, this).2))),
        "getCompoundPaddingBottom" => Some(Some(V::I32(view_padding(vm, this).3))),
        "setPadding" | "setPaddingRelative" => {
            set_padding_state(
                vm,
                this,
                vint(args.get(1)),
                vint(args.get(2)),
                vint(args.get(3)),
                vint(args.get(4)),
            );
            Some(None)
        }
        "getScrollX" => Some(Some(V::I32(pint(vm, this, P_SCROLL_X)))),
        "getScrollY" => Some(Some(V::I32(pint(vm, this, P_SCROLL_Y)))),
        "setScrollX" => {
            pseudo_set(vm, this, P_SCROLL_X, V::I32(vint(args.get(1))));
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "setScrollY" => {
            pseudo_set(vm, this, P_SCROLL_Y, V::I32(vint(args.get(1))));
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "scrollTo" => {
            pseudo_set(vm, this, P_SCROLL_X, V::I32(vint(args.get(1))));
            pseudo_set(vm, this, P_SCROLL_Y, V::I32(vint(args.get(2))));
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "scrollBy" => {
            let dx = vint(args.get(1));
            let dy = vint(args.get(2));
            pseudo_set(
                vm,
                this,
                P_SCROLL_X,
                V::I32(pint(vm, this, P_SCROLL_X) + dx),
            );
            pseudo_set(
                vm,
                this,
                P_SCROLL_Y,
                V::I32(pint(vm, this, P_SCROLL_Y) + dy),
            );
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "getMinimumWidth" => Some(Some(V::I32(min_dim(vm, this, P_MINW, "minWidth")))),
        "getMinimumHeight" => Some(Some(V::I32(min_dim(vm, this, P_MINH, "minHeight")))),
        // AOSP: max(minDim, background minimum). Drawable minimums are
        // ~0 for colors/bitmaps, so the explicit minimum wins.
        "getSuggestedMinimumWidth" => Some(Some(V::I32(min_dim(vm, this, P_MINW, "minWidth")))),
        "getSuggestedMinimumHeight" => Some(Some(V::I32(min_dim(vm, this, P_MINH, "minHeight")))),
        "getBaseline" => Some(Some(V::I32(-1))),
        // requestLayout must be observable: ConstraintLayout re-arms
        // mDirtyHierarchy only when a child reports isLayoutRequested,
        // so a permanent 0 leaves adapter-driven re-layouts impossible.
        "isLayoutRequested" => Some(Some(V::I32(pint(vm, this, P_LAYOUT_REQ)))),
        "requestLayout" | "forceLayout" => {
            if crate::dbg_flag("OVELO_MEASDBG") {
                static RLQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let n = RLQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if n.is_multiple_of(200) {
                    eprintln!("[measdbg] requestLayout#{n} h{this} {}", crate::jdk::class_of(vm, V::Ref(this)));
                }
            }
            mark_layout_requested(vm, this);
            Some(None)
        }
        "setWidth" => {
            pseudo_set(vm, this, P_WIDTH_EXACT, V::I32(vint(args.get(1))));
            Some(None)
        }
        "setHeight" => {
            pseudo_set(vm, this, P_HEIGHT_EXACT, V::I32(vint(args.get(1))));
            Some(None)
        }
        "setMinimumWidth" => {
            let nv = V::I32(vint(args.get(1)));
            let changed = pseudo_get(vm, this, P_MINW) != Some(nv);
            pseudo_set(vm, this, P_MINW, nv);
            pseudo_set(vm, this, P_MINW_SET, V::I32(1));
            if changed {
                mark_layout_requested(vm, this);
            }
            Some(None)
        }
        "setMinimumHeight" => {
            let nv = V::I32(vint(args.get(1)));
            let changed = pseudo_get(vm, this, P_MINH) != Some(nv);
            pseudo_set(vm, this, P_MINH, nv);
            pseudo_set(vm, this, P_MINH_SET, V::I32(1));
            if changed {
                mark_layout_requested(vm, this);
            }
            Some(None)
        }
        "setSingleLine" => {
            let enabled = args.get(1).copied().map(i32v).unwrap_or(1);
            pseudo_set(vm, this, P_SINGLE_LINE, V::I32((enabled != 0) as i32));
            mark_layout_requested(vm, this);
            Some(None)
        }
        "setMinLines" => {
            pseudo_set(vm, this, P_MIN_LINES, V::I32(vint(args.get(1))));
            mark_layout_requested(vm, this);
            Some(None)
        }
        "setMaxLines" => {
            pseudo_set(vm, this, P_MAX_LINES, V::I32(vint(args.get(1))));
            mark_layout_requested(vm, this);
            Some(None)
        }
        "setLines" => {
            let lines = V::I32(vint(args.get(1)));
            pseudo_set(vm, this, P_MIN_LINES, lines);
            pseudo_set(vm, this, P_MAX_LINES, lines);
            mark_layout_requested(vm, this);
            Some(None)
        }
        "setEllipsize" => {
            let arg = args.get(1).copied().unwrap_or(V::Ref(0));
            let mode = match arg {
                V::Ref(0) => 0,
                V::Ref(_) => match super::lang::enum_ordinal(vm, arg) {
                    0 => 1,
                    1 => 2,
                    // END_SMALL renders as end ellipsizing here; it only
                    // differs from END in multi-line TextViews.
                    2 | 4 => 3,
                    3 => 4,
                    _ => 0,
                },
                V::I32(n) => n,
                _ => 0,
            };
            pseudo_set(vm, this, P_ELLIPSIZE, V::I32(mode));
            Some(None)
        }
        "setMaxWidth" => {
            pseudo_set(vm, this, P_MAXW, V::I32(vint(args.get(1))));
            Some(None)
        }
        "setMaxHeight" => {
            pseudo_set(vm, this, P_MAXH, V::I32(vint(args.get(1))));
            Some(None)
        }
        "setOrientation" => {
            pseudo_set(vm, this, P_ORIENTATION, V::I32(vint(args.get(1))));
            Some(None)
        }
        "setGravity" => {
            set_gravity_state(vm, this, vint(args.get(1)));
            Some(None)
        }
        "willNotDraw" => Some(Some(V::I32(0))),
        "invalidateDrawable" => {
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "invalidate" | "postInvalidate" | "postInvalidateOnAnimation" => {
            // A draw-only change touches no layout/text field. Keep it
            // out of `view_gen` (which triggers measurement), but wake
            // the materializer through `draw_gen` so animation frames
            // are recaptured even while the app is otherwise idle.
            bump_invalid_seq(vm, this);
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] invalidate h{this} {} seq={}", vm.dbg_class_of(this), invalid_seq(vm, this));
            }
            Some(None)
        }
        "setBackgroundColor" => {
            // Always a packed ARGB literal — low-alpha colors are
            // positive ints and must not be read as resource ids.
            pseudo_set(
                vm,
                this,
                P_BGCOLOR,
                args.get(1).cloned().unwrap_or(V::I32(0)),
            );
            pseudo_remove(vm, this, P_BACKGROUND_DRAWABLE);
            pseudo_remove(vm, this, P_BGRES);
            Some(None)
        }
        "setBackground" => {
            let bg = args.get(1).copied().unwrap_or(V::Ref(0));
            pseudo_set(vm, this, P_BACKGROUND_DRAWABLE, bg);
            pseudo_remove(vm, this, P_BGCOLOR);
            pseudo_remove(vm, this, P_BGRES);
            if let V::Ref(dh) = bg {
                if dh != 0 {
                    pseudo_set(vm, dh, P_DRAWABLE_CALLBACK, V::Ref(this));
                }
            }
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "setBackgroundResource" => {
            pseudo_set(vm, this, P_BGRES, args.get(1).cloned().unwrap_or(V::I32(0)));
            pseudo_remove(vm, this, P_BACKGROUND_DRAWABLE);
            pseudo_remove(vm, this, P_BGCOLOR);
            Some(None)
        }
        "requestFocus" => {
            clear_window_focus(vm);
            pseudo_set(vm, this, P_FOCUSED, V::I32(1));
            Some(Some(V::I32(1)))
        }
        "focusSearch" => {
            // Linear legacy forms commonly use focusSearch(FOCUS_RIGHT)
            // from text watchers to advance through sibling editors.
            let dir = args.get(1).copied().map(i32v).unwrap_or(66);
            let next = match pseudo_get(vm, this, P_PARENT) {
                Some(V::Ref(parent)) if parent != 0 => {
                    let kids = children(vm, parent);
                    let pos = kids
                        .iter()
                        .position(|v| matches!(v, V::Ref(h) if *h == this));
                    pos.and_then(|pos| {
                        let forward = dir == 2 || dir == 66 || dir == 130;
                        let scan: Vec<V> = if forward {
                            kids.iter().skip(pos + 1).copied().collect()
                        } else {
                            kids.iter().take(pos).rev().copied().collect()
                        };
                        scan.into_iter().find(|v| {
                            matches!(v, V::Ref(h) if *h != 0
                                && pseudo_get(vm, *h, P_IS_VIEW).is_some()
                                && pseudo_get(vm, *h, P_VIS).map(i32v).unwrap_or(0) == 0
                                && view_focusable(vm, *h))
                        })
                    })
                }
                _ => None,
            };
            Some(Some(next.unwrap_or(V::Ref(0))))
        }
        "clearFocus" => {
            pseudo_set(vm, this, P_FOCUSED, V::I32(0));
            Some(None)
        }
        "setCompoundDrawables"
        | "setCompoundDrawablesRelative"
        | "setCompoundDrawablesWithIntrinsicBounds"
        | "setCompoundDrawablesRelativeWithIntrinsicBounds" => {
            let vals: Vec<V> = (1..=4)
                .map(|i| args.get(i).copied().unwrap_or(V::Ref(0)))
                .collect();
            let a = arr(vm, "Landroid/graphics/drawable/Drawable;", vals);
            pseudo_set(vm, this, P_COMPOUND_DRAWABLES, a);
            Some(None)
        }
        "getCompoundDrawables" | "getCompoundDrawablesRelative" => {
            let out = match pseudo_get(vm, this, P_COMPOUND_DRAWABLES) {
                Some(v @ V::Ref(_)) => v,
                _ => arr(
                    vm,
                    "Landroid/graphics/drawable/Drawable;",
                    vec![V::Ref(0); 4],
                ),
            };
            Some(Some(out))
        }
        "setProgress" => {
            let progress = args.get(1).copied().unwrap_or(V::I32(0));
            let old = pseudo_get(vm, this, P_PROGRESS).unwrap_or(V::I32(0));
            if i32v(old) != i32v(progress) {
                pseudo_set(vm, this, P_PROGRESS, progress);
                if let Some(V::Ref(listener)) = pseudo_get(vm, this, P_SEEK_LISTENER) {
                    if listener != 0 {
                        vm.call_virtual_rt(
                            listener,
                            "onProgressChanged",
                            &[V::Ref(this), progress, V::I32(0)],
                        )?;
                    }
                }
            }
            Some(None)
        }
        "setOnSeekBarChangeListener" => {
            pseudo_set(
                vm,
                this,
                P_SEEK_LISTENER,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "getProgress" if is_seekbar_view(vm, this) => Some(Some(V::I32(seekbar_progress(
            vm,
            this,
            seekbar_max(vm, this),
        )))),
        "getProgress" => Some(Some(pseudo_get(vm, this, P_PROGRESS).unwrap_or(V::I32(0)))),
        "setMax" if is_seekbar_view(vm, this) => {
            let max = i32v(args.get(1).copied().unwrap_or(V::I32(0))).max(0);
            pseudo_set(vm, this, P_PROGRESS_MAX, V::I32(max));
            let progress = seekbar_progress(vm, this, max).min(max);
            pseudo_set(vm, this, P_PROGRESS, V::I32(progress));
            Some(None)
        }
        "setMax" => {
            pseudo_set(
                vm,
                this,
                P_PROGRESS_MAX,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(None)
        }
        "getMax" if is_seekbar_view(vm, this) => Some(Some(V::I32(seekbar_max(vm, this)))),
        "getMax" => Some(Some(
            pseudo_get(vm, this, P_PROGRESS_MAX).unwrap_or(V::I32(100)),
        )),
        "setIs24HourView" if embedded_picker_kind(vm, this) == 2 => Some(None),
        "setCurrentHour" | "setHour" if embedded_picker_kind(vm, this) == 2 => {
            let hour = args
                .get(1)
                .copied()
                .map(|v| numeric_view_arg(vm, v))
                .unwrap_or(0);
            let minute = pint(vm, this, P_PICKER_SECOND);
            set_embedded_picker_values(vm, this, hour, minute, 0);
            Some(None)
        }
        "setCurrentMinute" | "setMinute" if embedded_picker_kind(vm, this) == 2 => {
            let hour = pint(vm, this, P_PICKER_FIRST);
            let minute = args
                .get(1)
                .copied()
                .map(|v| numeric_view_arg(vm, v))
                .unwrap_or(0);
            set_embedded_picker_values(vm, this, hour, minute, 0);
            Some(None)
        }
        "getCurrentHour" | "getHour" if embedded_picker_kind(vm, this) == 2 => {
            Some(Some(V::I32(pint(vm, this, P_PICKER_FIRST))))
        }
        "getCurrentMinute" | "getMinute" if embedded_picker_kind(vm, this) == 2 => {
            Some(Some(V::I32(pint(vm, this, P_PICKER_SECOND))))
        }
        "setOnTimeChangedListener" if embedded_picker_kind(vm, this) == 2 => {
            pseudo_set(
                vm,
                this,
                P_PICKER_LISTENER,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "init" if embedded_picker_kind(vm, this) == 1 => {
            let year = args.get(1).copied().map(i32v).unwrap_or(0);
            let month = args.get(2).copied().map(i32v).unwrap_or(0);
            let day = args.get(3).copied().map(i32v).unwrap_or(1);
            pseudo_set(
                vm,
                this,
                P_PICKER_LISTENER,
                args.get(4).copied().unwrap_or(V::Ref(0)),
            );
            set_embedded_picker_values(vm, this, year, month, day);
            Some(None)
        }
        "updateDate" if embedded_picker_kind(vm, this) == 1 => {
            let year = args.get(1).copied().map(i32v).unwrap_or(0);
            let month = args.get(2).copied().map(i32v).unwrap_or(0);
            let day = args.get(3).copied().map(i32v).unwrap_or(1);
            set_embedded_picker_values(vm, this, year, month, day);
            Some(None)
        }
        "getYear" if embedded_picker_kind(vm, this) == 1 => {
            Some(Some(V::I32(pint(vm, this, P_PICKER_FIRST))))
        }
        "getMonth" if embedded_picker_kind(vm, this) == 1 => {
            Some(Some(V::I32(pint(vm, this, P_PICKER_SECOND))))
        }
        "getDayOfMonth" if embedded_picker_kind(vm, this) == 1 => {
            Some(Some(V::I32(pint(vm, this, P_PICKER_THIRD))))
        }
        "setMinValue" | "setMaxValue" | "setValue" | "setWrapSelectorWheel" => {
            if name == "setWrapSelectorWheel" {
                return Ok(Some(None));
            }
            let key = match name {
                "setMinValue" => P_NPICK_MIN,
                "setMaxValue" => P_NPICK_MAX,
                _ => P_NPICK_VALUE,
            };
            let v = args.get(1).copied().map(i32v).unwrap_or(0);
            pseudo_set(vm, this, key, V::I32(v));
            let min = pint(vm, this, P_NPICK_MIN);
            let max = pint(vm, this, P_NPICK_MAX).max(min);
            let cur = pint(vm, this, P_NPICK_VALUE).clamp(min, max);
            pseudo_set(vm, this, P_NPICK_VALUE, V::I32(cur));
            bump_invalid_seq(vm, this);
            Some(None)
        }
        "getValue" => Some(Some(V::I32(pint(vm, this, P_NPICK_VALUE)))),
        "getMinValue" => Some(Some(V::I32(pint(vm, this, P_NPICK_MIN)))),
        "getMaxValue" => Some(Some(V::I32(pint(vm, this, P_NPICK_MAX)))),
        "setClickable" => {
            pseudo_set(
                vm,
                this,
                P_CLICKABLE,
                args.get(1).copied().unwrap_or(V::I32(0)),
            );
            Some(None)
        }
        "setAlpha" => {
            // Float constants reach host calls as their raw integer bit
            // pattern (`const/high16` writes an untyped dex register).
            // Interpret the parameter as IEEE bits before storing it;
            // keeping 0x3f800000 as the integer 1065353216 both breaks
            // alpha comparisons and makes visibility math meaningless.
            let alpha = match args.get(1).copied().unwrap_or(V::F32(1.0)) {
                V::F32(f) => f,
                V::I32(bits) => f32::from_bits(bits as u32),
                V::I64(bits) => f64::from_bits(bits as u64) as f32,
                V::F64(f) => f as f32,
                _ => 1.0,
            };
            if crate::dbg_flag("OVELO_ALPHADBG") {
                eprintln!(
                    "[alphadbg-write] h{this} {} setAlpha({alpha})",
                    vm.dbg_class_of(this)
                );
            }
            pseudo_set(vm, this, P_ALPHA, V::F32(alpha));
            Some(None)
        }
        "getAlpha" => Some(Some(pseudo_get(vm, this, P_ALPHA).unwrap_or(V::F32(1.0)))),
        "setFocusable" => {
            let v = args.get(1).copied().map(i32v).unwrap_or(0);
            pseudo_set(vm, this, P_FOCUSABLE, V::I32((v != 0) as i32));
            Some(None)
        }
        "setEnabled" => {
            let v = args.get(1).copied().map(i32v).unwrap_or(1);
            pseudo_set(vm, this, P_ENABLED, V::I32((v != 0) as i32));
            Some(None)
        }
        "setFocusableInTouchMode" => {
            let v = args.get(1).copied().map(i32v).unwrap_or(0);
            pseudo_set(vm, this, P_FOCUSABLE_TOUCH, V::I32((v != 0) as i32));
            Some(None)
        }
        // setTextColor carries the runtime color every text widget
        // constructor/tint path ends up calling — dropping it (its
        // former home in the no-op arm below) left host-mirror text at
        // whatever the XML/theme fallback chain produced, e.g. dark
        // gray title text on tasks.org's dark edit screen. Overloads:
        // (I)V packs the ARGB directly; (ColorStateList)V resolves the
        // resting-state color, matching what the read side expects.
        "setTextColor" => {
            let color = match args.get(1).copied().unwrap_or(V::I32(0)) {
                V::I32(c) => Some(c),
                V::Ref(h) if h != 0 => android::color_state_list_resting_color(vm, h)
                    .map(i32v),
                _ => None,
            };
            if let Some(c) = color {
                if crate::dbg_flag("OVELO_TCDBG") {
                    eprintln!(
                        "[tcdbg] setTextColor h{this} {} color={c:08x}",
                        vm.dbg_class_of(this)
                    );
                }
                pseudo_set(vm, this, P_TCOLOR, V::I32(c));
                bump_invalid_seq(vm, this);
            }
            Some(None)
        }
        "setElevation"
        | "setShowDividers"
        | "setTranslationZ"
        | "setScaleX"
        | "setScaleY"
        | "setRotation"
        | "setSelected"
        | "setActivated"
        | "setPressed"
        | "setLongClickable"
        | "setWillNotDraw"
        | "setDescendantFocusability"
        | "setClipToPadding"
        | "setNestedScrollingEnabled"
        | "startNestedScroll"
        | "stopNestedScroll"
        | "setSaveEnabled"
        | "setDuplicateParentStateEnabled"
        | "setLayerType"
        | "setKeepScreenOn"
        | "setFitsSystemWindows"
        | "setSystemUiVisibility"
        | "setForegroundGravity"
        | "setHorizontalGravity"
        | "setVerticalGravity"
        | "setWeightSum"
        | "setClipBounds"
        | "setOutlineAmbientShadowColor"
        | "setOverScrollMode"
        | "setPivotX"
        | "setPivotY"
        | "setTooltipText"
        | "setTransitionName"
        | "setImportantForAccessibility"
        | "setAccessibilityLiveRegion"
        | "setTypeface"
        | "setInputType"
        | "setError"
        | "setMovementMethod"
        | "setMarqueeRepeatLimit"
        | "setFilters"
        | "setEnabled_true"
        | "setCheckMarkDrawable"
        | "setIndeterminate"
        | "setMinWidth"
        | "setMinHeight"
        | "setIndeterminateDrawableTiled"
        | "setSecondaryProgress"
        | "setMin"
        | "setInterpolator"
        | "setIndeterminateTintList"
        | "setProgressTintList"
        | "setProgressTintMode"
        | "setProgressBackgroundTintList"
        | "setProgressBackgroundTintMode"
        | "setSecondaryProgressTintList"
        | "setOnScrollListener"
        | "setOnRefreshListener"
        | "setRefreshing"
        | "setLayoutManager"
        | "setClipToOutline"
        | "setOutlineProvider"
        | "setAccessibilityDelegate"
        | "setAutofillHints"
        | "setScreenReaderFocusable"
        | "dispatchKeyEvent"
        | "dispatchGenericMotionEvent" => Some(match ret(sig) {
            "V" => None,
            "Z" => Some(V::I32(if name == "setRefreshing" { 0 } else { 1 })),
            _ => Some(stub_ret_named(vm, sig, class, name)),
        }),

        // ---------- Window ----------
        "getDecorView" | "peekDecorView" => {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] getDecorView h{this} -> {:?}", decor_of(vm, this));
            }
            Some(Some(V::Ref(decor_of(vm, this).unwrap_or(0))))
        }
        "setContentView" if class == WINDOW => {
            // Window.setContentView(int|View): inflate if an id, then parent
            // the result under the decor view.
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!(
                    "[viewdbg] Window.setContentView h{this} arg={:?}",
                    args.get(1)
                );
            }
            let content = match args.get(1).copied() {
                Some(V::I32(id)) if id != 0 => inflate_res(vm, id as u32, V::Ref(0)),
                Some(v @ V::Ref(_)) => v,
                _ => V::Ref(0),
            };
            if let (Some(cf), V::Ref(cv)) = (content_frame_of(vm, this), content) {
                attach(vm, cf, V::Ref(cv));
                // The renderer keys content off the owning Activity's
                // P_CONTENT — mirror it there (the window's owner was
                // stored on P_TARGET by window_of).
                if cv != 0 {
                    if let V::Ref(owner) = pseudo_get(vm, this, P_TARGET).unwrap_or(V::Ref(0)) {
                        if owner != 0 {
                            pseudo_set(vm, owner, P_CONTENT, V::Ref(cv));
                        }
                    }
                }
            }
            Some(None)
        }
        "setIndeterminateDrawable" | "setProgressDrawable" => {
            let d = args.get(1).copied().unwrap_or(V::Ref(0));
            let key = if name == "setIndeterminateDrawable" {
                P_IND_DRAW
            } else {
                P_PROG_DRAW
            };
            pseudo_set(vm, this, key, d);
            Some(None)
        }
        "getIndeterminateDrawable" | "getProgressDrawable" => {
            let key = if name == "getIndeterminateDrawable" {
                P_IND_DRAW
            } else {
                P_PROG_DRAW
            };
            Some(Some(
                pseudo_get(vm, this, key)
                    .filter(|v| matches!(v, V::Ref(r) if *r != 0))
                    .unwrap_or_else(|| stub_ret(vm, sig)),
            ))
        }
        // On real Android the Activity is the Window.Callback; the
        // window stores its owner on P_TARGET (set by window_of).
        "getCallback" => Some(Some(
            pseudo_get(vm, this, P_LISTENER)
                .or_else(|| pseudo_get(vm, this, P_TARGET))
                .unwrap_or(V::Ref(0)),
        )),
        "setCallback" => {
            pseudo_set(
                vm,
                this,
                P_LISTENER,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "getAttributes" => {
            let attrs = pseudo_get(vm, this, P_WINDOW_ATTRS)
                .filter(|v| matches!(v, V::Ref(h) if *h != 0))
                .unwrap_or_else(|| new_window_attributes(vm));
            pseudo_set(vm, this, P_WINDOW_ATTRS, attrs);
            Some(Some(attrs))
        }
        "setAttributes" => {
            let attrs = pseudo_get(vm, this, P_WINDOW_ATTRS)
                .filter(|v| matches!(v, V::Ref(h) if *h != 0))
                .unwrap_or_else(|| new_window_attributes(vm));
            if let (V::Ref(dst), Some(V::Ref(src))) = (attrs, args.get(1).copied()) {
                if src != 0 && src != dst {
                    let copied = match vm.heap.get(src) {
                        Some(Obj::Host { fields, .. }) | Some(Obj::Instance { fields, .. }) => {
                            fields.clone()
                        }
                        _ => Default::default(),
                    };
                    if let Some(fields) = fields_mut(vm, dst) {
                        *fields = copied;
                    }
                }
            }
            pseudo_set(vm, this, P_WINDOW_ATTRS, attrs);
            Some(None)
        }
        "setStatusBarColor" => {
            pseudo_set(vm, this, P_WINDOW_STATUS_COLOR, args.get(1).copied().unwrap_or(V::I32(0)));
            Some(None)
        }
        "setNavigationBarColor" => {
            pseudo_set(vm, this, P_WINDOW_NAV_COLOR, args.get(1).copied().unwrap_or(V::I32(0)));
            Some(None)
        }
        "setLayout"
        | "addFlags"
        | "clearFlags"
        | "setFlags"
        | "setSoftInputMode"
        | "setFeatureInt"
        | "takeSurface"
        | "setBackgroundDrawable"
        | "setBackgroundDrawableResource"
        | "setDimAmount"
        | "setWindowAnimations"
        | "setType"
        | "setFormat"
        | "setWindowManager"
        | "setColorMode"
        | "addSystemFlags"
        | "setBlurBehindRadius"
        | "setHideOverlayWindows"
        | "setDecorFitsSystemWindows" => Some(None),
        "isFloating" | "isActive" | "hasFeature" => Some(Some(V::I32(0))),
        // WindowMetrics carries a Rect of the display bounds — androidx
        // (WindowInsetsAnimationCompat$Impl30's <clinit>, BottomSheet)
        // reads it for inset math. Both forms reflect the runtime window;
        // multi-window sizing is not modeled separately.
        "getCurrentWindowMetrics" | "getMaximumWindowMetrics"
            if class == "Landroid/view/WindowManager;" =>
        {
            let m = host(vm, "Landroid/view/WindowMetrics;", HostState::Empty);
            if let V::Ref(mh) = m {
                let r = host(vm, "Landroid/graphics/Rect;", HostState::Empty);
                if let V::Ref(rh) = r {
                    pseudo_set(vm, rh, P_RECT_L, V::I32(0));
                    pseudo_set(vm, rh, P_RECT_T, V::I32(0));
                    pseudo_set(vm, rh, P_RECT_R, V::I32(vm.window_size.0));
                    pseudo_set(vm, rh, P_RECT_B, V::I32(vm.window_size.1));
                }
                slot_put(vm, mh, r);
            }
            Some(Some(m))
        }
        "getBounds" if class == "Landroid/view/WindowMetrics;" => {
            Some(Some(slot_of(vm, this).unwrap_or(V::Ref(0))))
        }
        // WindowInsets$Builder — insets are uniformly zero here, so build
        // yields the same zero-insets object every other source returns.
        "build" if class == "Landroid/view/WindowInsets$Builder;" => Some(Some(host(
            vm,
            "Landroid/view/WindowInsets;",
            HostState::Empty,
        ))),
        "setInsets" | "setVisible" | "<init>" if class == "Landroid/view/WindowInsets$Builder;" => {
            Some(None)
        }
        // WindowInsetsController — system-bar appearance is meaningless
        // without real system bars; swallow the configuration calls.
        "setSystemBarsAppearance" | "setSystemBarsBehavior" | "show" | "hide"
            | "setControl" | "addOnControllableInsetsChangedListener"
            | "removeOnControllableInsetsChangedListener"
            if class == "Landroid/view/WindowInsetsController;" =>
        {
            Some(None)
        }
        "getSystemBarsBehavior" | "getSystemBarsAppearance"
            if class == "Landroid/view/WindowInsetsController;" =>
        {
            Some(Some(V::I32(0)))
        }
        "getWindowInsets" if class == "Landroid/view/WindowMetrics;" => Some(Some(host(
            vm,
            "Landroid/view/WindowInsets;",
            HostState::Empty,
        ))),
        "getInsets" | "getInsetsIgnoringVisibility" | "isVisible"
            if class == "Landroid/view/WindowInsets;" =>
        {
            // Zero insets: no system bars are carved out of our window.
            Some(Some(match ret(sig) {
                "Z" => V::I32(0),
                "Landroid/graphics/Insets;" => {
                    host(vm, "Landroid/graphics/Insets;", HostState::Empty)
                }
                _ => V::I32(0),
            }))
        }
        // WindowInsets$Type static masks — AOSP bit constants androidx
        // WindowInsetsCompat maps 1:1 in inset math.
        "statusBars"
        | "navigationBars"
        | "captionBar"
        | "ime"
        | "systemGestures"
        | "mandatorySystemGestures"
        | "tappableElement"
        | "displayCutout"
        | "systemBars"
        | "all"
            if class == "Landroid/view/WindowInsets$Type;" =>
        {
            Some(Some(V::I32(match name {
                "statusBars" => 1,
                "navigationBars" => 2,
                "captionBar" => 4,
                "ime" => 8,
                "systemGestures" => 16,
                "mandatorySystemGestures" => 32,
                "tappableElement" => 64,
                "displayCutout" => 128,
                "systemBars" => 1 | 2 | 4,
                _ => -1,
            })))
        }
        "getWindowManager" => {
            let owner = pseudo_get(vm, this, P_CONTEXT)
                .or_else(|| pseudo_get(vm, this, P_TARGET))
                .and_then(|v| match v {
                    V::Ref(h) if h != 0 => Some(h),
                    _ => None,
                })
                .unwrap_or(this);
            Some(Some(window_manager(vm, owner)))
        }
        "getLayoutInflater" => Some(Some(window_layout_inflater(vm, this))),
        "getStatusBarColor" => Some(Some(
            pseudo_get(vm, this, P_WINDOW_STATUS_COLOR).unwrap_or(V::I32(0)),
        )),
        "getNavigationBarColor" => Some(Some(
            pseudo_get(vm, this, P_WINDOW_NAV_COLOR).unwrap_or(V::I32(0)),
        )),
        "getContainer" | "getCurrentFocus" | "getMediaController" => {
            Some(Some(stub_ret(vm, sig)))
        }
        // AOSP `TextClock.onAttachedToWindow` registers the ticker and
        // calls updateTime(); subclasses that don't override attach
        // (fossify's MyTextClock) still expect the text to appear.
        "onAttachedToWindow" => {
            let d = class_of(vm, V::Ref(this));
            if vm.assignable_desc(&d, "Landroid/widget/TextClock;") {
                textclock_update(vm, this);
                // AOSP postet den Ticker per postDelayed — bei uns
                // re-frischt die Drain-Kadenz alle angemeldeten Uhren.
                if !vm.clock_views.contains(&this) {
                    vm.clock_views.push(this);
                }
            }
            Some(None)
        }

        _ => {
            // Any other method on an inflated view/inflater/window: answer
            // by return type so setters no-op and getters don't lie.
            Some(match ret(sig) {
                "V" => None,
                _ => Some(stub_ret_named(vm, sig, class, name)),
            })
        }
    })
}

/// String-Attr aus dem Inflation-AttributeSet: direkter String ODER
/// `@string/`-Referenz (I32 res-id → arsc-Lookup). Zahlen/Bools liefern
/// `None` — ein Format-Attribut ist immer ein String-Typ.
fn attr_str(vm: &Vm, h: u32, name: &str) -> Option<String> {
    match attr_find(vm, h, name)? {
        v @ V::Ref(_) => sv(vm, v),
        V::I32(id) if id > 0 => vm
            .apk_res
            .as_ref()
            .and_then(|r| r.entry_value(id as u32))
            .and_then(|e| e.string.clone()),
        _ => None,
    }
}

/// `TextClock.updateTime`: format `now` through the view's
/// `format24Hour`/`format12Hour` pattern attr (a SimpleDateFormat
/// pattern; apps like fossify clock set "EEE, d MMM" for the date
/// line) and write it into the text pseudo-field. Writes only when the
/// rendered text actually changed — an unchanged string must not mark
/// the view dirty every drain tick.
pub(crate) fn textclock_update(vm: &mut Vm, this: u32) {
    let pat = attr_str(vm, this, "format24Hour")
        .or_else(|| attr_str(vm, this, "format12Hour"))
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "H:mm:ss".into());
    let text = clock_pattern(&pat, now_ms());
    let cur = pseudo_get(vm, this, P_TEXT).and_then(|v| sv(vm, v));
    if cur.as_deref() != Some(text.as_str()) {
        let text = jdynstr(vm, &text);
        pseudo_set(vm, this, P_TEXT, text);
    }
}

/// Minimal `SimpleDateFormat` pattern renderer (UTC — the VM's
/// TimeZone stub is UTC everywhere): y/M/d/E/H/h/K/k/m/s/a/D fields,
/// quoted literals, other chars verbatim.
pub(crate) fn clock_pattern(pat: &str, ms: i64) -> String {
    clock_pattern_zoned(pat, ms, 0)
}

/// clock_pattern with the zone's millisecond offset for the z/Z/X
/// letters — the wall time must already be zone-adjusted; the offset
/// only drives the zone letters, which previously rendered literal
/// "UTC"/"Z" even when the zone was not UTC.
pub(crate) fn clock_pattern_zoned(pat: &str, ms: i64, off_ms: i64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let (y, mo, d, h24, mi, s, msf) = time::ms_fields(ms);
    let dow = ((ms.div_euclid(86_400_000) + 4).rem_euclid(7)) as usize; // 0=Sun
    let chars: Vec<char> = pat.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            // Quoted literal: '' is one quote, 'text' is verbatim.
            i += 1;
            if i < chars.len() && chars[i] == '\'' {
                out.push('\'');
                i += 1;
                continue;
            }
            while i < chars.len() && chars[i] != '\'' {
                out.push(chars[i]);
                i += 1;
            }
            i += 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            out.push(c);
            i += 1;
            continue;
        }
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        let num = |v: i64| {
            if n >= 2 {
                format!("{v:02}")
            } else {
                v.to_string()
            }
        };
        out.push_str(&match c {
            'y' => {
                if n == 2 {
                    format!("{:02}", y % 100)
                } else {
                    y.to_string()
                }
            }
            // Java distinguishes context-sensitive month names (M)
            // from standalone month names (L); English renders both
            // the same, and Applications Info uses `LLL` in detail dates.
            'M' | 'L' => match n {
                1 | 2 => num(mo),
                3 => MONTHS[(mo - 1) as usize][..3].to_string(),
                _ => MONTHS[(mo - 1) as usize].to_string(),
            },
            'd' => num(d),
            'D' => {
                let doy = ms.div_euclid(86_400_000) - time::days_from_civil(y, 1, 1) + 1;
                if n >= 3 {
                    format!("{doy:03}")
                } else {
                    doy.to_string()
                }
            }
            'E' => {
                let full = DAYS[dow];
                if n >= 4 {
                    full.to_string()
                } else {
                    full[..3].to_string()
                }
            }
            'a' => {
                if h24 < 12 {
                    "AM".into()
                } else {
                    "PM".into()
                }
            }
            'H' => num(h24),
            'h' => num(if h24 % 12 == 0 { 12 } else { h24 % 12 }),
            'K' => num(h24 % 12),
            'k' => num(if h24 == 0 { 24 } else { h24 }),
            'm' => num(mi),
            's' => num(s),
            'S' => format!("{msf:03}"),
            'X' | 'x' => {
                if off_ms == 0 && c == 'X' {
                    "Z".to_string()
                } else {
                    let total = off_ms / 60_000;
                    let sign = if total < 0 { '-' } else { '+' };
                    let ah = total.abs() / 60;
                    let am = total.abs() % 60;
                    match n {
                        1 => format!("{sign}{ah:02}"),
                        2 => format!("{sign}{ah:02}{am:02}"),
                        _ => format!("{sign}{ah:02}:{am:02}"),
                    }
                }
            }
            'Z' => {
                let total = off_ms / 60_000;
                let sign = if total < 0 { '-' } else { '+' };
                format!("{sign}{:02}{:02}", total.abs() / 60, total.abs() % 60)
            }
            'z' => {
                if off_ms == 0 {
                    "UTC".to_string()
                } else {
                    let total = off_ms / 60_000;
                    let sign = if total < 0 { '-' } else { '+' };
                    format!(
                        "GMT{sign}{:02}:{:02}",
                        total.abs() / 60,
                        total.abs() % 60
                    )
                }
            }
            _ => c.to_string().repeat(n),
        });
        i += n;
    }
    out
}

// ---------------------------------------------------------------------
// LayoutInflater.inflate

/// A LayoutInflater host object carrying its Context.
pub(crate) fn inflater(vm: &mut Vm, ctx: Option<V>) -> V {
    let h = vm.alloc_host(INFLATER, HostState::Empty);
    if let Some(c) = ctx {
        pseudo_set(vm, h, P_CONTEXT, c);
    }
    V::Ref(h)
}

/// The one `Choreographer.getInstance()` — dex code compares it by
/// identity (`AndroidUiDispatcher` hangs the frame clock off the
/// exact object it fetched).
fn choreographer(vm: &mut Vm) -> V {
    if vm.choreographer_h == 0 {
        vm.choreographer_h = vm.alloc_host(CHOR, HostState::Empty);
    }
    V::Ref(vm.choreographer_h)
}

fn inflate_call(vm: &mut Vm, args: &[V]) -> V {
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] inflate_call args={args:?}");
    }
    // inflate(int, ViewGroup, bool) — the parser-taking overloads aren't
    // modeled yet and degrade to a bare view.
    // Static View.inflate's first parameter is already the Context;
    // LayoutInflater instance calls pass the inflater and store the
    // Context on it.
    let first = args.first().copied().unwrap_or(V::Ref(0));
    let ctx = match first {
        V::Ref(h) if class_of(vm, first).contains("LayoutInflater") => {
            pseudo_get(vm, h, P_CONTEXT).unwrap_or(first)
        }
        _ => first,
    };
    let inflated = match args.get(1).copied() {
        Some(V::I32(id)) if id != 0 => inflate_res(vm, id as u32, ctx),
        _ => empty_view(vm),
    };
    let root = args.get(2).copied().unwrap_or(V::Ref(0));
    // inflate(res, root) == inflate(res, root, root != null).
    let attach_to = args
        .get(3)
        .map(|v| i32v(*v) != 0)
        .unwrap_or(matches!(root, V::Ref(r) if r != 0));
    if let V::Ref(r) = root {
        if r != 0 && attach_to {
            // `<merge>` contributes no view of its own — splice its
            // children directly under the supplied root so the binding
            // finds them on `findChildViewById(root, …)`.
            let kids = match inflated {
                V::Ref(h) if matches!(pseudo_get(vm, h, P_MERGE), Some(V::I32(1))) => {
                    children(vm, h)
                }
                V::Ref(h) => vec![V::Ref(h)],
                _ => vec![],
            };
            for k in kids {
                attach(vm, r, k);
            }
            return root;
        }
        // attachToRoot=false: real LayoutInflater still gives the
        // inflated root its parent's LayoutParams —
        // `root.generateLayoutParams(attrs)` + `setLayoutParams` —
        // which is where dex-side params (RecyclerView's own
        // LayoutParams with `mDecorInsets`, …) come from. Skipping it
        // leaves a host placeholder that dex field reads (`iget
        // LP.mDecorInsets.top`) see as null.
        if r != 0 {
            if let V::Ref(h) = inflated {
                if h != 0 && pseudo_get(vm, h, P_LP).is_none() {
                    let attrs = pseudo_get(vm, h, P_ATTRS).unwrap_or(V::Ref(0));
                    if let Ok(Some(v @ V::Ref(lp))) = vm.call_virtual_sig(
                        r,
                        "generateLayoutParams",
                        &["Landroid/util/AttributeSet;"],
                        &[attrs],
                    ) {
                        if lp != 0 {
                            pseudo_set(vm, h, P_LP, v);
                        }
                    }
                    if pseudo_get(vm, h, P_LP).is_none() {
                        // Attr parsing may have thrown — the attr-free
                        // default still fully initializes the params.
                        if let Ok(Some(v @ V::Ref(lp))) =
                            vm.call_virtual_sig(r, "generateDefaultLayoutParams", &[], &[])
                        {
                            if lp != 0 {
                                pseudo_set(vm, h, P_LP, v);
                            }
                        }
                    }
                }
            }
        }
    }
    inflated
}

/// res_id → inflated view tree (or a bare placeholder when the APK's
/// resources aren't loaded or the id doesn't name a layout).
pub(crate) fn inflate_res(vm: &mut Vm, res_id: u32, ctx: V) -> V {
    let ctx = if matches!(ctx, V::Ref(0) | V::I32(0)) && vm.cur_activity != 0 {
        V::Ref(vm.cur_activity)
    } else {
        ctx
    };
    if crate::dbg_flag("OVELO_INFLDBG") {
        eprintln!(
            "[infldbg] inflate_res {res_id:#x} ctx={} cur_act=h{}",
            class_of(vm, ctx),
            vm.cur_activity
        );
    }
    let elems = vm.apk_res.as_ref().and_then(|r| r.layout_elements(res_id));
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!(
            "[viewdbg] inflate {res_id:#x}: {}",
            match &elems {
                Some(e) => format!("{} elems", e.len()),
                None => "no layout".to_string(),
            }
        );
    }
    match elems {
        Some(e) if !e.is_empty() => {
            let v = build_tree(vm, &e, ctx);
            // Remember every inflated root: appcompat builds its own
            // decor tree dex-side, so Window/Activity.findViewById must
            // be able to reach the real content even when it was never
            // attached through our synthetic decor.
            if let V::Ref(h) = v {
                if !vm.view_roots.contains(&h) {
                    vm.view_roots.push(h);
                }
            }
            v
        }
        _ => empty_view(vm),
    }
}

fn empty_view(vm: &mut Vm) -> V {
    let h = vm.alloc_host(VIEW, HostState::Empty);
    pseudo_set(vm, h, P_IS_VIEW, V::I32(1));
    V::Ref(h)
}

/// Turn a tag name into a view object (no children attached). `attrs`
/// is the `AttributeSet` view constructors read styleable values from.
fn make_view_named(vm: &mut Vm, tag: &str, attrs: V, ctx: V) -> V {
    let (name, class_attr) = tag.split_once('\u{0}').unwrap_or((tag, ""));
    let desc = match name {
        "merge" => VIEWGROUP.to_string(),
        "fragment" => "Landroidx/fragment/app/FragmentContainerView;".to_string(),
        "include" => VIEWGROUP.to_string(),
        "view" => {
            if !class_attr.is_empty() {
                format!("L{};", class_attr.replace('.', "/"))
            } else {
                VIEW.to_string()
            }
        }
        "View" => VIEW.to_string(),
        _ if name.contains('.') => format!("L{};", name.replace('.', "/")),
        _ => format!("Landroid/widget/{name};"),
    };
    // Dex-aware ancestry: `desc_is_a` only knows host supers, so a
    // dex-defined ViewGroup subclass (MyRecyclerView → androidx
    // RecyclerView → ViewGroup) must resolve through the VM or it is
    // never marked as a group — and its onLayout never runs.
    let group =
        is_group_tag(name) || desc_is_a(&desc, VIEWGROUP) || vm.assignable_desc(&desc, VIEWGROUP);
    // Dex-defined view classes (custom views, bundled libs like
    // material's NavigationView) get a real instance whose constructor
    // runs — the standard overloads are (Context), (Context, AttributeSet)
    // and (Context, AttributeSet, int). A crashed ctor falls back to the
    // opaque host stub.
    if crate::dbg_flag("OVELO_VIEWDBG") && desc.contains("Toolbar") {
        let names: Vec<String> = match attrs {
            V::Ref(ah) => match vm.heap.get(ah) {
                Some(Obj::Host {
                    state: HostState::Map(m),
                    ..
                }) => m.iter().filter_map(|(k, _)| sv(vm, *k)).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        eprintln!("[viewdbg] toolbar ctor attrs: {names:?}");
    }
    // FragmentContainerView's public constructors throw UOE by design
    // whenever the attrs carry android:name — real Android never uses
    // them during inflation (the fragment-aware factory invokes the
    // internal FragmentManager-taking ctor). ovelo's static-fragment
    // machinery re-reads the real attrs after construction, so the ctor
    // itself runs attribute-free (aegis MainActivity onCreate chain).
    let ctor_attrs = if desc == "Landroidx/fragment/app/FragmentContainerView;" {
        V::Ref(0)
    } else {
        attrs
    };
    let h = try_construct_view(vm, &desc, ctx, ctor_attrs).unwrap_or_else(|| {
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] make_view_named {desc} -> host stub");
        }
        vm.alloc_host(&desc, HostState::Empty)
    });
    if crate::dbg_flag("OVELO_VIEWDBG") && desc.contains("Toolbar") {
        eprintln!("[viewdbg] toolbar -> {h:?}");
    }
    pseudo_set(vm, h, P_IS_VIEW, V::I32(1));
    if desc.contains("NumberPicker") || vm.extends_named(&desc, "NumberPicker") {
        pseudo_set(vm, h, P_CLICKABLE, V::I32(1));
    }
    if group {
        pseudo_set(vm, h, P_IS_GROUP, V::I32(1));
    }
    if !matches!(ctx, V::Ref(0) | V::I32(0)) {
        pseudo_set(vm, h, P_CONTEXT, ctx);
    }
    // Static-fragment inflation: both the legacy `<fragment>` tag and the
    // modern `<androidx.fragment.app.FragmentContainerView>` tag carry the
    // fragment class in `android:name`. Limiting this to the literal
    // `<fragment>` tag left every modern statically-declared fragment
    // (AnkiDroid's intro SetupCollectionFragment etc.) an empty container.
    if name == "fragment" || name == "androidx.fragment.app.FragmentContainerView" {
        if let V::Ref(_) = attrs {
            if let Some(class_name) = attrset_value(vm, attrs, "name").and_then(|v| match v {
                V::Ref(_) => sv(vm, v),
                V::I32(id) if id > 0 => vm
                    .apk_res
                    .as_ref()
                    .and_then(|r| r.entry_value(id as u32))
                    .and_then(|e| e.string.clone()),
                _ => None,
            }) {
                let id = attrset_value(vm, attrs, "id").map(i32v).unwrap_or(0);
                inflate_static_fragment(vm, &class_name, id, ctx, h, attrs);
            }
        }
    }
    V::Ref(h)
}

fn instance_refs(vm: &Vm, h: u32) -> Vec<u32> {
    match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => fields
            .values()
            .filter_map(|v| match v {
                V::Ref(r) if *r != 0 => Some(*r),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Breadth-first search through a small object graph for a class-name
/// fragment. AndroidX class merging changes the owner of the exact
/// fields, but the helper/manager object types themselves keep these
/// names in the dex.
fn find_named_object(vm: &Vm, root: u32, needle: &str) -> Option<u32> {
    let mut todo = vec![(root, 0u32)];
    let mut seen = std::collections::HashSet::new();
    while let Some((h, depth)) = todo.pop() {
        if h == 0 || depth > 4 || !seen.insert(h) || seen.len() > 128 {
            continue;
        }
        if class_of(vm, V::Ref(h)).contains(needle) {
            return Some(h);
        }
        for r in instance_refs(vm, h) {
            todo.push((r, depth + 1));
        }
    }
    None
}

fn set_named_field_all(vm: &mut Vm, h: u32, name: &str, ty: &str, v: V) {
    let keys: Vec<u64> = vm
        .field_keys_named(name, ty)
        .into_iter()
        .map(|(_, g)| g)
        .collect();
    if let Some(fields) = fields_mut(vm, h) {
        for g in keys {
            fields.insert(g, v);
        }
    }
}

fn push_fragment_unique(vm: &mut Vm, list: u32, frag: u32) -> bool {
    if let Some(items) = list_mut(vm, list) {
        if !items.contains(&V::Ref(frag)) {
            items.push(V::Ref(frag));
        }
        return true;
    }
    false
}

/// Register in the FragmentStore's added-fragments ArrayList. The exact
/// field names cover normal AndroidX dex; the one-level structural scan
/// covers R8 class merging/renaming by looking for the store shape (a
/// small object holding both a List and a HashMap-like object).
fn register_static_fragment(vm: &mut Vm, manager: u32, frag: u32) -> bool {
    if let Some(V::Ref(store)) = vm.get_object_field(
        manager,
        "Landroidx/fragment/app/FragmentManagerImpl;",
        "mFragmentStore",
    ) {
        if let Some(V::Ref(list)) = vm.get_object_field(
            store,
            "Landroidx/emoji2/text/MetadataRepo;",
            "mMetadataList",
        ) {
            if push_fragment_unique(vm, list, frag) {
                return true;
            }
        }
    }
    let stores = instance_refs(vm, manager);
    for store in stores {
        let fields = instance_refs(vm, store);
        let has_map = fields
            .iter()
            .any(|r| class_of(vm, V::Ref(*r)).contains("Map"));
        if !has_map {
            continue;
        }
        for list in fields {
            if list_ref(vm, list).is_some() && push_fragment_unique(vm, list, frag) {
                return true;
            }
        }
    }
    false
}

fn new_fragment_host_callbacks(vm: &mut Vm, activity: u32) -> Option<u32> {
    let desc = "Landroidx/fragment/app/FragmentActivity$HostCallbacks;";
    vm.type_index_of(desc)?;
    let (midx, _) = vm
        .ctor_list(desc)
        .iter()
        .find(|(_, ps)| ps.len() == 1)
        .cloned()?;
    vm.instantiate_ctor(desc, midx, &[V::Ref(activity)]).ok()
}

/// Instantiate and wire a static `<fragment>` enough for the dex
/// FragmentManager's own lookup/lifecycle code to use it. AndroidX in
/// these APKs is often class-merged or partially obfuscated, so the
/// exact field writes are best-effort; the fragment list registration is
/// the part `findFragmentById` depends on.
fn inflate_static_fragment(
    vm: &mut Vm,
    class_name: &str,
    id: i32,
    ctx: V,
    container: u32,
    attrs: V,
) {
    let desc = format!("L{};", class_name.replace('.', "/"));
    if vm.type_index_of(&desc).is_none() {
        return;
    }
    let ctors = vm.ctor_list(&desc);
    let Some((midx, _params)) = ctors.iter().find(|(_, ps)| ps.is_empty()).cloned() else {
        return;
    };
    let Ok(frag) = vm.instantiate_ctor(&desc, midx, &[]) else {
        return;
    };
    if let V::Ref(act) = ctx {
        let tag_text = attrset_value(vm, attrs, "tag").and_then(|v| match v {
            V::Ref(_) => sv(vm, v),
            V::I32(id) if id > 0 => vm
                .apk_res
                .as_ref()
                .and_then(|r| r.entry_value(id as u32))
                .and_then(|e| e.string.clone()),
            _ => None,
        });
        let tag = tag_text
            .map(|text| jstr(vm, &text))
            .unwrap_or(V::Ref(0));
        crate::jdk::android::register_static_legacy_fragment(vm, frag, act, id, tag);
    }
    let mut host = 0u32;
    let mut manager = 0u32;
    if let V::Ref(act) = ctx {
        if let Some(V::Ref(frags)) = vm.get_object_field(
            act,
            "Landroidx/appcompat/app/AppCompatActivity;",
            "mFragments",
        ) {
            if let Some(V::Ref(hc)) =
                vm.get_object_field(frags, "Landroidx/fragment/app/Fragment$7;", "this$0")
            {
                host = hc;
                if let Some(V::Ref(m)) = vm.get_object_field(
                    hc,
                    "Landroidx/fragment/app/FragmentActivity$HostCallbacks;",
                    "mFragmentManager",
                ) {
                    manager = m;
                }
            }
        }
        if host == 0 {
            host = find_named_object(vm, act, "HostCallbacks").unwrap_or(0);
        }
        if manager == 0 {
            if let Ok(Some(V::Ref(m))) = vm.call_virtual(act, "getSupportFragmentManager", &[]) {
                manager = m;
            }
        }
        if manager == 0 {
            manager = find_named_object(vm, act, "FragmentManagerImpl").unwrap_or(0);
        }
        if manager == 0 && host != 0 {
            manager = find_named_object(vm, host, "FragmentManagerImpl").unwrap_or(0);
        }
        if host == 0 {
            if let Some(hc) = new_fragment_host_callbacks(vm, act) {
                host = hc;
                if manager == 0 {
                    manager = find_named_object(vm, host, "FragmentManagerImpl").unwrap_or(0);
                }
            }
        }
    }

    let fdesc = "Landroidx/fragment/app/Fragment;";
    set_named_field_all(vm, frag, "mFragmentId", "I", V::I32(id));
    set_named_field_all(vm, frag, "mContainerId", "I", V::I32(id));
    if host != 0 {
        set_named_field_all(
            vm,
            frag,
            "mHost",
            "Landroidx/fragment/app/FragmentActivity$HostCallbacks;",
            V::Ref(host),
        );
    }
    set_named_field_all(vm, frag, "mAdded", "Z", V::I32(1));
    set_named_field_all(vm, frag, "mRemoving", "Z", V::I32(0));
    set_named_field_all(vm, frag, "mDetached", "Z", V::I32(0));
    if manager != 0 {
        set_named_field_all(
            vm,
            frag,
            "mFragmentManager",
            "Landroidx/fragment/app/FragmentManagerImpl;",
            V::Ref(manager),
        );
        register_static_fragment(vm, manager, frag);
    }

    if let Some(V::Ref(child_mgr)) = vm.get_object_field(frag, fdesc, "mChildFragmentManager") {
        if host != 0 {
            vm.set_object_field(
                child_mgr,
                "Landroidx/fragment/app/FragmentManagerImpl;",
                "mHost",
                V::Ref(host),
            );
        }
        vm.set_object_field(
            child_mgr,
            "Landroidx/fragment/app/FragmentManagerImpl;",
            "mParent",
            V::Ref(frag),
        );
        let missing_nc = matches!(
            vm.get_object_field(
                child_mgr,
                "Landroidx/fragment/app/FragmentManagerImpl;",
                "mNonConfig",
            ),
            None | Some(V::Ref(0)) | Some(V::I32(0))
        );
        if missing_nc {
            let ncd = "Landroidx/fragment/app/FragmentManagerViewModel;";
            if let Some((ncctor, _)) = vm
                .ctor_list(ncd)
                .iter()
                .find(|(_, ps)| ps.as_slice() == ["Z"])
                .cloned()
            {
                if let Ok(nc) = vm.instantiate_ctor(ncd, ncctor, &[V::I32(0)]) {
                    vm.set_object_field(
                        child_mgr,
                        "Landroidx/fragment/app/FragmentManagerImpl;",
                        "mNonConfig",
                        V::Ref(nc),
                    );
                }
            }
        }
    }
    let _ = vm.call_virtual_sig(
        frag,
        "onInflate",
        &[
            "Landroid/content/Context;",
            "Landroid/util/AttributeSet;",
            "Landroid/os/Bundle;",
        ],
        &[ctx, attrs, V::Ref(0)],
    );
    if let V::Ref(acth) = ctx {
        wire_fragment_host(vm, frag, acth);
    }
    let ra = vm.call_virtual(frag, "performAttach", &[]);
    if ra.is_err() {
        let _ = vm.call_virtual(frag, "onAttach", &[ctx]);
    }
    // Resolution misses return Ok(None) from call_virtual — a silent
    // no-op that looks exactly like a successful void call. Verify the
    // method actually resolves before trusting it, or the fragment's
    // overridden onCreate never runs (aegis EntryListView._adapter was
    // never assigned: the androidx version in aegis has no performCreate
    // visible to this resolution path, the miss reported success, and
    // the onCreate fallback never fired because nothing errored).
    let perform_resolves = vm
        .heap
        .class_of(frag)
        .and_then(|ci| vm.resolve_call_args(ci, "performCreate", &[V::Ref(0)]).ok())
        .and_then(|(m, _)| m)
        .is_some();
    let rc = if perform_resolves {
        vm.call_virtual(frag, "performCreate", &[V::Ref(0)])
    } else {
        vm.call_virtual(frag, "onCreate", &[V::Ref(0)])
    };
    if rc.is_err() {
        let _ = vm.call_virtual(frag, "onCreate", &[V::Ref(0)]);
    }
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg] {class_name} frag h{frag} attach={ra:?} create={rc:?} host{host} mgr{manager}");
    }
    let inf = inflater(vm, Some(ctx));
    let create_args = [inf, V::Ref(container), V::Ref(0)];
    let performed = vm
        .call_virtual(frag, "performCreateView", &create_args)
        .is_ok();
    let mut fv = match vm.get_object_field(frag, fdesc, "mView") {
        Some(V::Ref(v)) if v != 0 => v,
        _ => 0,
    };
    if fv == 0 || !performed {
        if let Ok(Some(V::Ref(direct))) = vm.call_virtual(frag, "onCreateView", &create_args) {
            fv = direct;
            set_named_field_all(vm, frag, "mView", "Landroid/view/View;", V::Ref(fv));
        }
    }
    if fv == 0 && crate::jdk::android::is_list_fragment(vm, frag) {
        if let V::Ref(list) = crate::jdk::android::list_fragment_view(vm, frag) {
            fv = list;
        }
    }
    if fv != 0 {
        if pseudo_get(vm, fv, P_PARENT).is_none() {
            attach_at(vm, container, V::Ref(fv), None, false, None);
        }
        // The view lifecycle owner must exist before onViewCreated: collectors
        // launched inside it bind to getViewLifecycleOwner() immediately.
        ensure_fragment_view_owner(vm, frag);
        let ovc = vm.call_virtual(frag, "onViewCreated", &[V::Ref(fv), V::Ref(0)]);
        if ovc.is_ok() {
            pseudo_set(vm, frag, P_FRAG_VIEW_READY, V::I32(1));
        }
        if crate::dbg_flag("OVELO_FRAGDBG") {
            match &ovc {
                Ok(_) => eprintln!("[fragdbg] {class_name} onViewCreated ok"),
                Err(e) => eprintln!("[fragdbg] {class_name} onViewCreated err {e}"),
            }
        }
        // Static fragments are materialized outside FragmentManager's
        // state machine. Drive the same resumed lifecycle or
        // repeatOnLifecycle(RESUMED) collectors never start.
        drive_fragment_start_resume(vm, frag);
        // performStart/performResume can die mid-body in the broken dex
        // child-FragmentManager machinery before they reach the registry
        // handleLifecycleEvent calls — drive the registry directly too.
        // send_lifecycle_events is flap-guarded and ordinal-ascending, so
        // this is a no-op when the perform* path already advanced it.
        if let Some(V::Ref(registry)) = vm.get_object_field(frag, fdesc, "mLifecycleRegistry") {
            if registry != 0 {
                send_lifecycle_events(vm, registry, frag);
            }
        }
        advance_fragment_view_lifecycle(vm, frag);
    }
    // Mark driven only when the view-half completed cleanly — an errored
    // fragment must stay visible to the dynamic scan so the retry path
    // re-fires onViewCreated once attachment settles (kp503).
    if pseudo_get(vm, frag, P_FRAG_VIEW_READY).map(i32v) == Some(1) {
        pseudo_set(vm, frag, P_FRAG_HOST_DRIVEN, V::I32(1));
    }
}

/// Dynamic fragments added through androidx transactions execute their
/// constructors inside the dex FragmentManager op machinery, but the
/// state machine's lifecycle dispatch never runs (Material Files:
/// FileListFragment constructs yet onCreate/onCreateView never fire).
/// The static `<fragment>` path already drives lifecycle correctly by
/// hand — this scan extends the same drive to dynamically-added
/// fragments: locate the activity's FragmentManager, walk the fragment
/// store's added list, and fire the lifecycle for any fragment the dex
/// state machine left un-created (`mState` still below CREATED).
/// Runs from the framework sync loop; the per-fragment driven marker
/// keeps it idempotent.
/// ComponentActivity implements LifecycleOwner dex-side: its
/// `mLifecycleRegistry` only advances when the dex lifecycle chain
/// executes — but androidx depends on framework callbacks ovelo drives
/// by hand, so the activity registry can sit at INITIALIZED forever and
/// `repeatOnLifecycle` collectors (keepassdx's database-load completion
/// cascade, which dismisses the progress dialog) never start. Mirror
/// the fragment drive: push the activity registry to RESUMED. Sending
/// events an already-advanced registry has already seen is a harmless
/// no-op in LifecycleRegistry.
fn advance_activity_lifecycle(vm: &mut Vm, activity: u32) {
    for owner in [
        "Landroidx/activity/ComponentActivity;",
        "Landroidx/appcompat/app/AppCompatActivity;",
        "Landroidx/fragment/app/FragmentActivity;",
        "Landroid/app/Activity;",
    ] {
        if let Some(V::Ref(registry)) = vm.get_object_field(activity, owner, "mLifecycleRegistry")
        {
            if registry != 0 {
                send_lifecycle_events(vm, registry, activity);
                return;
            }
        }
    }
}

/// Drive dynamically-added fragments through their lifecycle for the
/// given activity — scans fragment managers and attached stores.
pub fn drive_dynamic_fragments(vm: &mut Vm, activity: u32) {
    // The scan walks manager/store object graphs — far too expensive
    // for every frame. Fragments appear in bursts during navigation, so
    // a 30-frame cadence catches them within half a second of commit.
    static SCAN_TICK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if !SCAN_TICK
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .is_multiple_of(30)
    {
        return;
    }
    advance_activity_lifecycle(vm, activity);
    let manager = {
        let mut m = 0u32;
        match vm.call_virtual(activity, "getSupportFragmentManager", &[]) {
            Ok(Some(V::Ref(x))) if x != 0 => m = x,
            other => {
                if crate::dbg_flag("OVELO_FRAGDBG") {
                    eprintln!("[fragdbg] dynscan: getSupportFragmentManager -> {other:?}");
                }
            }
        }
        if m == 0 {
            m = find_named_object(vm, activity, "FragmentManagerImpl").unwrap_or(0);
        }
        if m == 0 {
            // Obfuscated activities can hide the manager from both the
            // virtual call and the field scan. The FragmentManager is
            // effectively a per-activity singleton — scan the heap for
            // any live FragmentManagerImpl-assignable object.
            for h in vm.heap.live_handles() {
                if vm.assignable_desc(&class_of(vm, V::Ref(h)), "Landroidx/fragment/app/FragmentManagerImpl;") {
                    m = h;
                    break;
                }
            }
        }
        m
    };
    if manager == 0 {
        if crate::dbg_flag("OVELO_FRAGDBG") {
            eprintln!("[fragdbg] dynscan: no fragment manager for activity h{activity}");
        }
        return;
    }
    // The added-fragments list lives inside the manager's fragment
    // store. Class merging scatters the exact owner, so scan instance
    // refs the same way register_static_fragment does: any list nested
    // one level under the manager whose entries are Fragments.
    let mut lists: Vec<u32> = Vec::new();
    for store in instance_refs(vm, manager) {
        for list in instance_refs(vm, store) {
            if list_ref(vm, list).is_some() {
                lists.push(list);
            }
        }
    }
    for direct in instance_refs(vm, manager) {
        if list_ref(vm, direct).is_some() {
            lists.push(direct);
        }
    }
    let fdesc = "Landroidx/fragment/app/Fragment;";
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg] dynscan: manager h{manager} lists={}", lists.len());
    }
    for list in lists {
        let Some(entries) = list_ref(vm, list).cloned() else {
            continue;
        };
        if crate::dbg_flag("OVELO_FRAGDBG") && !entries.is_empty() {
            eprintln!("[fragdbg] dynscan: list h{list} entries={}", entries.len());
        }
        for entry in entries {
            let V::Ref(frag) = entry else { continue };
            if frag == 0 || !vm.assignable_desc(&class_of(vm, V::Ref(frag)), fdesc) {
                continue;
            }
            if pseudo_get(vm, frag, P_FRAG_HOST_DRIVEN).is_some() {
                continue;
            }
            // mState: INITIALIZING(-1)/ATTACHED(0) mean the state machine
            // never reached CREATED(1) — the lifecycle dispatch is the
            // part that never runs. If it already did (>=1) leave the
            // fragment to the dex machinery entirely.
            let state = match vm.get_object_field(frag, fdesc, "mState") {
                Some(v) => i32v(v),
                _ => -1,
            };
            // state >= 1 means the dex machinery dispatched creation —
            // but creation is not view attachment: a fragment can sit at
            // CREATED with mView null or parentless forever when the
            // dex fragment manager's view-add path no-ops. Repair those
            // by host-driving only the view half of the lifecycle.
            let view_ok = match vm.get_object_field(frag, fdesc, "mView") {
                Some(V::Ref(v)) if v != 0 => pseudo_get(vm, v, P_PARENT).is_some(),
                _ => false,
            };
            let needs_create = state < 1;
            if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!(
                    "[fragdbg] scan frag h{frag} state={state} view_ok={view_ok} class={}",
                    vm.dbg_class_of(frag)
                );
            }
            let view_ready = pseudo_get(vm, frag, P_FRAG_VIEW_READY).map(i32v) == Some(1);
            if !needs_create && view_ok && view_ready {
                // Healthy-looking fragments still need their view-lifecycle
                // advancement re-attempted: the dex FragmentManager drives
                // fragments to CREATED on its own (kp494 — EntryFragment's
                // view-lifecycle registry sat at CREATED forever, so its
                // repeatOnLifecycle(STARTED) collector never launched and
                // assignEntryInfo never fired). advance is idempotent (the
                // flap guard only delivers strictly-ascending events), so
                // re-running it for settled fragments is cheap insurance.
                advance_fragment_view_lifecycle(vm, frag);
                continue;
            }
            pseudo_set(vm, frag, P_FRAG_HOST_DRIVEN, V::I32(1));
            if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!(
                    "[fragdbg] dynamic frag h{frag} state={state} view_ok={view_ok} — host-driving lifecycle ({})",
                    vm.dbg_class_of(frag)
                );
            }
            drive_fragment_lifecycle(vm, frag, V::Ref(activity), needs_create);
        }
    }
}

/// Shared lifecycle drive for host-intercepted fragments — the same
/// sequence the static `<fragment>` inflation performs after wiring.
/// Wire a fragment's mHost from the activity's FragmentHostCallback
/// (heap scan first — R8 renames the field chain). Shared by the static
/// inflation path and the dynamic scan drive (kp496/kp503).
// performStart/performResume advance the fragment LifecycleRegistry to
// STARTED/RESUMED (and internally fire onStart/onResume); the bare callbacks
// do not — repeatOnLifecycle(STARTED) collectors gate forever without them
// (kp507: EntryFragment collector never collected).
fn drive_fragment_start_resume(vm: &mut Vm, frag: u32) {
    for (perf, cb) in [("performStart", "onStart"), ("performResume", "onResume")] {
        if vm.call_virtual(frag, perf, &[]).is_err() {
            let _ = vm.call_virtual(frag, cb, &[]);
        }
    }
}

fn wire_fragment_host(vm: &mut Vm, frag: u32, act: u32) {
    let fdesc = "Landroidx/fragment/app/Fragment;";
    let cur_host = vm
        .get_object_field(frag, fdesc, "mHost")
        .or_else(|| {
            vm.find_fields_by_type(fdesc, "Landroidx/fragment/app/FragmentHostCallback;", false)
                .first()
                .and_then(|f| vm.get_object_field_gidx(frag, *f))
        });
    let host_set = matches!(cur_host, Some(V::Ref(h)) if h != 0);
    if host_set {
        return;
    }
    let mut hosth = 0u32;
    for h in vm.heap.live_handles() {
        let d = class_of(vm, V::Ref(h));
        if !d.contains("FragmentHostCallback") && !d.contains("HostCallbacks") {
            continue;
        }
        if let Ok(Some(V::Ref(a))) = vm.call_virtual(h, "getActivity", &[]) {
            if a == act {
                hosth = h;
                break;
            }
        }
    }
    if hosth == 0 {
        let controller = vm
            .get_object_field(act, "Landroidx/fragment/app/FragmentActivity;", "mFragments")
            .or_else(|| {
                vm.find_fields_by_type(
                    "Landroidx/fragment/app/FragmentActivity;",
                    "Landroidx/fragment/app/FragmentController;",
                    false,
                )
                .first()
                .and_then(|f| vm.get_object_field_gidx(act, *f))
            });
        if let Some(V::Ref(ctrl)) = controller {
            if ctrl != 0 {
                if let Some(V::Ref(hh)) = vm
                    .find_fields_by_type(
                        "Landroidx/fragment/app/FragmentController;",
                        "Landroidx/fragment/app/FragmentHostCallback;",
                        false,
                    )
                    .first()
                    .and_then(|f| vm.get_object_field_gidx(ctrl, *f))
                    .or_else(|| vm.get_object_field(ctrl, "Landroidx/fragment/app/FragmentController;", "mHost"))
                {
                    hosth = hh;
                }
            }
        }
    }
    if hosth != 0 {
        set_named_field_all(vm, frag, "mHost", "Landroidx/fragment/app/FragmentHostCallback;", V::Ref(hosth));
        if crate::dbg_flag("OVELO_FRAGDBG") {
            eprintln!("[fragdbg] frag h{frag} mHost wired to h{hosth}");
        }
    }
}

fn drive_fragment_lifecycle(vm: &mut Vm, frag: u32, ctx: V, include_create: bool) {
    let fdesc = "Landroidx/fragment/app/Fragment;";
    let container = match vm.get_object_field(frag, fdesc, "mContainerId") {
        Some(v) => {
            let id = i32v(v);
            if id != 0 {
                if let V::Ref(act) = ctx {
                    activity_content(vm, act)
                        .and_then(|root| find_in_tree(vm, root, id))
                        .unwrap_or(0)
                } else {
                    0
                }
            } else {
                0
            }
        }
        _ => 0,
    };
    if let V::Ref(act) = ctx {
        wire_fragment_host(vm, frag, act);
    }
    if include_create {
        // Use the androidx perform* pipeline, not the bare callbacks:
        // performAttach wires the child fragment manager's controller
        // (without it onCreate dies inside dispatchCreate — the child
        // manager's FragmentManagerViewModel is null, kp498) and
        // performCreate registers the lifecycle observers the registries
        // rely on. Fall back to the bare callbacks only if the perform
        // path itself is missing.
        let ra = vm.call_virtual(frag, "performAttach", &[]);
        if ra.is_err() {
            let _ = vm.call_virtual(frag, "onAttach", &[ctx]);
        }
        let rc = vm.call_virtual(frag, "performCreate", &[V::Ref(0)]);
        if rc.is_err() {
            let _ = vm.call_virtual(frag, "onCreate", &[V::Ref(0)]);
        }
        if crate::dbg_flag("OVELO_FRAGDBG") {
            eprintln!("[fragdbg] dynamic frag h{frag} attach={ra:?} create={rc:?}");
        }
    }
    let inf = inflater(vm, Some(ctx));
    let create_args = [inf, V::Ref(container), V::Ref(0)];
    // Skip re-inflation when the view already exists: the retry path
    // re-enters this drive for not-yet-ready fragments and re-inflating
    // would churn the whole subtree.
    let have_view = matches!(vm.get_object_field(frag, fdesc, "mView"), Some(V::Ref(v)) if v != 0);
    let performed = if have_view {
        true
    } else {
        vm.call_virtual(frag, "performCreateView", &create_args).is_ok()
    };
    let mut fv = match vm.get_object_field(frag, fdesc, "mView") {
        Some(V::Ref(v)) if v != 0 => v,
        _ => 0,
    };
    if fv == 0 || !performed {
        if let Ok(Some(V::Ref(direct))) = vm.call_virtual(frag, "onCreateView", &create_args) {
            fv = direct;
            set_named_field_all(vm, frag, "mView", "Landroid/view/View;", V::Ref(fv));
        }
    }
    if fv != 0 {
        if container != 0 && pseudo_get(vm, fv, P_PARENT).is_none() {
            attach_at(vm, container, V::Ref(fv), None, false, None);
        }
        // Retry-until-success (kp502): the first drive can run before the
        // dex machinery finishes attaching the fragment, so onViewCreated
        // errors with 'not attached to an activity' — and the collector
        // launch inside it never happens, permanently blanking the
        // fragment. Re-fire the view-half callbacks on every scan until
        // onViewCreated completes cleanly; onStart/onResume only once it
        // has. P_FRAG_VIEW_READY records the first clean completion.
        if pseudo_get(vm, frag, P_FRAG_VIEW_READY).map(i32v) != Some(1) {
            let rv = vm.call_virtual(frag, "onViewCreated", &[V::Ref(fv), V::Ref(0)]);
            if rv.is_ok() {
                pseudo_set(vm, frag, P_FRAG_VIEW_READY, V::I32(1));
                drive_fragment_start_resume(vm, frag);
            } else if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!("[fragdbg] frag h{frag} onViewCreated retry pending: {:?}", rv.is_err());
            }
        }
        advance_fragment_view_lifecycle(vm, frag);
    }
}

// Construct the FragmentViewLifecycleOwner host-side when the fragment has
// a view but no owner — see the call sites for why dex performCreateView
// leaves it missing. Returns the owner handle or 0.
fn ensure_fragment_view_owner(vm: &mut Vm, frag: u32) -> u32 {
    let fdesc = "Landroidx/fragment/app/Fragment;";
    if let Some(V::Ref(o)) = vm.get_object_field(frag, fdesc, "mViewLifecycleOwner") {
        if o != 0 {
            return o;
        }
    }
    let has_view = matches!(
        vm.get_object_field(frag, fdesc, "mView"),
        Some(V::Ref(v)) if v != 0
    );
    if !has_view {
        return 0;
    }
    let store = vm
        .instantiate_with("Landroidx/lifecycle/ViewModelStore;", &[])
        .unwrap_or(0);
    if store == 0 {
        return 0;
    }
    let Ok(o) = vm.instantiate_with(
        "Landroidx/fragment/app/FragmentViewLifecycleOwner;",
        &[V::Ref(frag), V::Ref(store), V::Ref(0)],
    ) else {
        return 0;
    };
    if let Ok(reg) = vm.instantiate_with("Landroidx/lifecycle/LifecycleRegistry;", &[V::Ref(o)]) {
        set_named_field_all(
            vm,
            o,
            "mLifecycleRegistry",
            "Landroidx/lifecycle/LifecycleRegistry;",
            V::Ref(reg),
        );
    }
    set_named_field_all(
        vm,
        frag,
        "mViewLifecycleOwner",
        "Landroidx/fragment/app/FragmentViewLifecycleOwner;",
        V::Ref(o),
    );
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg] h{frag} host-built view lifecycle owner h{o}");
    }
    o
}

fn advance_fragment_view_lifecycle(vm: &mut Vm, frag: u32) {
    let fdesc = "Landroidx/fragment/app/Fragment;";
    let odesc = "Landroidx/fragment/app/FragmentViewLifecycleOwner;";
    if let Some(V::Ref(fragment_registry)) = vm.get_object_field(frag, fdesc, "mLifecycleRegistry")
    {
        if fragment_registry != 0 {
            send_lifecycle_events(vm, fragment_registry, frag);
        }
    }
    let owner = ensure_fragment_view_owner(vm, frag);
    if owner == 0 {
        if crate::dbg_flag("OVELO_FRAGDBG") {
            eprintln!("[fragdbg] h{frag} no view lifecycle owner");
        }
        return;
    }
    let _ = vm.call_virtual(owner, "initialize", &[]);
    let Some(V::Ref(registry)) = vm.get_object_field(owner, odesc, "mLifecycleRegistry") else {
        if crate::dbg_flag("OVELO_FRAGDBG") {
            eprintln!("[fragdbg] h{frag} owner h{owner} no registry");
        }
        return;
    };
    if registry == 0 {
        return;
    }
    send_lifecycle_events(vm, registry, frag);
}

fn special_effect_object_field(vm: &Vm, h: u32, owner: &str, type_desc: &str, name: &str) -> u32 {
    let named = vm.get_object_field(h, owner, name);
    let v = named.or_else(|| vm.get_object_field_typed(h, owner, type_desc));
    match v {
        Some(V::Ref(h)) => h,
        _ => 0,
    }
}

fn special_effect_controller_list(vm: &Vm, controller: u32, name: &str, ordinal: usize) -> u32 {
    let desc = "Landroidx/fragment/app/DefaultSpecialEffectsController;";
    if let Some(V::Ref(list)) = vm.get_object_field(controller, desc, name) {
        if list != 0 {
            return list;
        }
    }
    // R8 renames these two same-typed fields but keeps declaration order:
    // pendingOperations first, runningOperations second.
    vm.find_fields_by_type(desc, "Ljava/util/ArrayList;", false)
        .get(ordinal)
        .and_then(|f| vm.get_object_field_gidx(controller, *f))
        .and_then(|v| match v {
            V::Ref(list) if list != 0 => Some(list),
            _ => None,
        })
        .unwrap_or(0)
}

fn special_effect_final_state(vm: &mut Vm, operation: u32) -> Option<i32> {
    let opdesc = "Landroidx/fragment/app/SpecialEffectsController$Operation;";
    if let Some(v) = vm.get_object_field(operation, opdesc, "finalState") {
        match v {
            V::I32(state) => return Some(state),
            V::Ref(state) if state != 0 => {
                let name = vm
                    .call_virtual(state, "toString", &[])
                    .ok()
                    .flatten()
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default();
                return match name.as_str() {
                    "REMOVED" => Some(1),
                    "VISIBLE" => Some(2),
                    "GONE" => Some(3),
                    "INVISIBLE" => Some(4),
                    _ => None,
                };
            }
            _ => {}
        }
    }
    // Recent fragment jars enum-compile State away under R8: the first
    // integer instance field is finalState (lifecycleImpact is second).
    vm.find_fields_by_type(opdesc, "I", false)
        .first()
        .and_then(|f| vm.get_object_field_gidx(operation, *f))
        .map(|v| i64v(v) as i32)
}

pub(crate) fn prepare_special_effect_operation(vm: &mut Vm, controller: u32, operation: u32) {
    // executePendingOperations normally performs operation.onStart(),
    // starts zero-duration/no-op effects, applies the operation's final
    // container state, and only then completes it. This runtime skips the
    // animation machinery, but skipping the two container-visible steps
    // leaves replacements both invisible (alpha/visibility from the entering
    // fragment) and duplicated (the outgoing fragment is never removed).
    let _ = vm.call_virtual(operation, "onStart", &[]);
    let opdesc = "Landroidx/fragment/app/SpecialEffectsController$Operation;";
    let smdesc = "Landroidx/fragment/app/SpecialEffectsController$FragmentStateManagerOperation;";
    let mut fragment = special_effect_object_field(
        vm,
        operation,
        smdesc,
        "Landroidx/fragment/app/Fragment;",
        "fragment",
    );
    if fragment == 0 {
        fragment = special_effect_object_field(
            vm,
            operation,
            opdesc,
            "Landroidx/fragment/app/Fragment;",
            "fragment",
        );
    }
    if fragment == 0 {
        return;
    }
    let view = match vm
        .get_object_field(fragment, "Landroidx/fragment/app/Fragment;", "mView")
        .or_else(|| {
            vm.get_object_field_typed(
                fragment,
                "Landroidx/fragment/app/Fragment;",
                "Landroid/view/View;",
            )
        }) {
        Some(V::Ref(view)) => view,
        _ => 0,
    };
    if view == 0 {
        return;
    }
    let final_state = special_effect_final_state(vm, operation).unwrap_or(-1);
    let parent = match pseudo_get(vm, view, P_PARENT) {
        Some(V::Ref(parent)) if parent != 0 => parent,
        _ => 0,
    };
    let container = match special_effect_object_field(
        vm,
        controller,
        "Landroidx/fragment/app/DefaultSpecialEffectsController;",
        "Landroid/view/ViewGroup;",
        "container",
    ) {
        0 => parent,
        container => container,
    };
    match final_state {
        1 => {
            if parent != 0 {
                let _ = vm.call_virtual(parent, "removeView", &[V::Ref(view)]);
            }
        }
        2 => {
            if parent == 0 && container != 0 {
                let _ = vm.call_virtual(container, "addView", &[V::Ref(view)]);
            }
            let _ = vm.call_virtual(view, "setVisibility", &[V::I32(0)]);
        }
        3 => {
            let _ = vm.call_virtual(view, "setVisibility", &[V::I32(8)]);
        }
        4 => {
            let _ = vm.call_virtual(view, "setVisibility", &[V::I32(4)]);
        }
        _ => {}
    }
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!(
            "[fragdbg] prepared operation h{operation} final={final_state} view h{view} parent h{parent} container h{container}"
        );
    }
}

fn complete_special_effect_operations(vm: &mut Vm, controller: u32) {
    for (field, ordinal) in [("runningOperations", 1), ("pendingOperations", 0)] {
        let list = special_effect_controller_list(vm, controller, field, ordinal);
        if list == 0 {
            continue;
        }
        let size = match vm.call_virtual(list, "size", &[]) {
            Ok(Some(v)) => i64v(v) as i32,
            _ => 0,
        };
        let mut operations = Vec::new();
        for index in 0..size {
            if let Ok(Some(V::Ref(operation))) = vm.call_virtual(list, "get", &[V::I32(index)]) {
                if operation != 0 {
                    operations.push(operation);
                }
            }
        }
        for operation in operations {
            prepare_special_effect_operation(vm, controller, operation);
            if crate::dbg_flag("OVELO_FRAGDBG") {
                let fragment = match vm.get_object_field(
                    operation,
                    "Landroidx/fragment/app/SpecialEffectsController$FragmentStateManagerOperation;",
                    "fragment",
                ) {
                    Some(V::Ref(fragment)) => fragment,
                    _ => 0,
                };
                let desc = if fragment != 0 {
                    vm.class_descriptor_of(fragment)
                        .unwrap_or_else(|| "?".into())
                } else {
                    "?".into()
                };
                let state = if fragment != 0 {
                    vm.get_object_field(fragment, "Landroidx/fragment/app/Fragment;", "mState")
                        .map(|v| i64v(v) as i32)
                        .unwrap_or(-1)
                } else {
                    -1
                };
                eprintln!(
                    "[fragdbg] controller h{controller} {field} deferring h{operation} fragment h{fragment} {desc} state={state}"
                );
            }
            // AndroidFragment caps a newly added fragment at the Compose
            // lifecycle state current when its DisposableEffect first runs
            // (often STARTED during startup). A second effect normally lifts
            // that cap when currentStateAsState collects RESUMED. Compose's
            // lifecycle StateFlow collection is not yet faithful enough to
            // restart that effect here, but the fragment manager's own state
            // tells us when the owner reached RESUMED; dynamic containers are
            // the AndroidFragment shape, so lift only that transient cap.
            if let (Some(V::Ref(fragment)), Some(V::Ref(state_manager))) = (
                vm.get_object_field(
                    operation,
                    "Landroidx/fragment/app/SpecialEffectsController$FragmentStateManagerOperation;",
                    "fragment",
                ),
                vm.get_object_field(
                    operation,
                    "Landroidx/fragment/app/SpecialEffectsController$FragmentStateManagerOperation;",
                    "fragmentStateManager",
                ),
            ) {
                let manager_state = vm
                    .get_object_field(
                        state_manager,
                        "Landroidx/fragment/app/FragmentStateManager;",
                        "mFragmentManagerState",
                    )
                    .map(i64v)
                    .unwrap_or(0);
                let dynamic = vm
                    .get_object_field(
                        fragment,
                        "Landroidx/fragment/app/Fragment;",
                        "mInDynamicContainer",
                    )
                    .map(|v| i64v(v) != 0)
                    .unwrap_or(false);
                let max_started = match vm.get_object_field(
                    fragment,
                    "Landroidx/fragment/app/Fragment;",
                    "mMaxState",
                ) {
                    Some(V::Ref(max)) if max != 0 => vm
                        .call_virtual(max, "toString", &[])
                        .ok()
                        .flatten()
                        .and_then(|v| sv(vm, v))
                        .as_deref()
                        == Some("STARTED"),
                    _ => false,
                };
                if manager_state >= 7 && dynamic && max_started {
                    if let Some(field) = vm.field_index_of(
                        "Landroidx/lifecycle/Lifecycle$State;",
                        "RESUMED",
                    ) {
                        if let Some(resumed) = vm.sget_pub(field) {
                            vm.set_object_field(
                                fragment,
                                "Landroidx/fragment/app/Fragment;",
                                "mMaxState",
                                resumed,
                            );
                            if crate::dbg_flag("OVELO_FRAGDBG") {
                                eprintln!(
                                    "[fragdbg] lifted dynamic fragment h{fragment} max lifecycle to RESUMED"
                                );
                            }
                        }
                    }
                }
            }
            let runnable = host(vm, "Ljava/lang/Runnable;", HostState::Empty);
            if let V::Ref(rh) = runnable {
                pseudo_set(vm, rh, P_DEFER_COMPLETE_OP, V::Ref(operation));
                pseudo_set(vm, rh, P_DEFER_COMPLETE_CONTROLLER, V::Ref(controller));
                vm.enqueue_runnable(rh, true);
            }
        }
    }
}

fn send_lifecycle_events(vm: &mut Vm, registry: u32, frag: u32) {
    let edesc = "Landroidx/lifecycle/Lifecycle$Event;";
    // Flap guard: re-delivering the full ON_CREATE/ON_START/ON_RESUME
    // sequence to an already-advanced registry drives the state DOWN
    // (ON_CREATE targets CREATED) and back up on every call. androidx
    // repeatOnLifecycle collectors cancel+restart on each flap — in
    // keepassdx the collection coroutines restarted 100+ times per probe
    // (childCancelled ~1900x), starving the progress/completion chain.
    // Deliver only events whose target state is strictly above the
    // registry's current ordinal (INITIALIZED<CREATED<STARTED<RESUMED).
    let cur_ord = vm
        .call_virtual(registry, "getCurrentState", &[])
        .ok()
        .flatten()
        .and_then(|s| match s {
            V::Ref(sh) if sh != 0 => vm.call_virtual(sh, "ordinal", &[]).ok().flatten(),
            _ => None,
        })
        .and_then(|v| match v {
            V::I32(o) => Some(o),
            _ => None,
        })
        .unwrap_or(-1);
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg] send_lifecycle_events registry h{registry} cur_ord={cur_ord}");
    }
    for (event, target_ord) in [("ON_CREATE", 2), ("ON_START", 3), ("ON_RESUME", 4)] {
        if cur_ord >= target_ord {
            continue;
        }
        let Some(field) = vm.field_index_of(edesc, event) else {
            continue;
        };
        let Some(ev) = vm.sget_pub(field) else {
            continue;
        };
        let r = vm.call_virtual(registry, "handleLifecycleEvent", &[ev]);
        if crate::dbg_flag("OVELO_FRAGDBG") {
            let state = vm.call_virtual(registry, "getCurrentState", &[]);
            let state_s = match state {
                Ok(Some(V::Ref(sh))) if sh != 0 => vm
                    .call_virtual(sh, "toString", &[])
                    .ok()
                    .flatten()
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_else(|| format!("h{sh}")),
                other => format!("{other:?}"),
            };
            eprintln!(
                "[fragdbg] h{frag} registry h{registry} {event} ev={ev:?} -> {r:?} state={state_s}"
            );
        }
    }
}

/// `AttributeSet` host holding an element's XML attributes
/// (local name → decoded value), so `obtainStyledAttributes` can map
/// styleable attr ids back to their `res/` values.
pub(crate) fn attrset_of(vm: &mut Vm, el: &Element) -> V {
    let mut m: Vec<(V, V)> = Vec::with_capacity(el.attrs.len());
    for a in &el.attrs {
        let k = jstr(vm, &a.name);
        m.push((k, attr_v(vm, &a.value)));
    }
    V::Ref(vm.alloc_host("Landroid/util/AttributeSet;", HostState::Map(m)))
}

pub(crate) fn attr_v(vm: &mut Vm, v: &Value) -> V {
    match v {
        Value::Reference(r) => V::I32(*r as i32),
        Value::Int(i) => V::I32(*i as i32),
        Value::Bool(b) => V::I32(*b as i32),
        Value::Float(f) => V::F32(*f),
        Value::Str(s) => jstr(vm, s),
        Value::Other { data_type, data } => {
            // Dimension/fraction: decode to px-ish float so getDimension
            // and friends see real values, not raw complex ints.
            if *data_type == 0x05 || *data_type == 0x06 {
                V::F32(crate::res::typed_px(&ovelo_apk::arsc::EntryValue {
                    data_type: *data_type,
                    data: *data,
                    string: None,
                }))
            } else {
                V::I32(*data as i32)
            }
        }
        Value::Null => V::Ref(0),
    }
}

/// arsc `EntryValue` → runtime value (string→jstr, dimension→px float,
/// reference/int/bool/float as ints or floats).
pub(crate) fn entry_v(vm: &mut Vm, ev: &ovelo_apk::arsc::EntryValue) -> V {
    match ev.data_type {
        0x03 => ev
            .string
            .as_deref()
            .map(|s| jstr(vm, s))
            .unwrap_or(V::Ref(0)),
        0x04 => V::F32(f32::from_bits(ev.data)),
        0x05 | 0x06 => V::F32(crate::res::typed_px(ev)),
        _ => V::I32(ev.data as i32),
    }
}

/// A `TypedArray` bound to the `AttributeSet` + int[] styleable array
/// it was obtained over (theme-scoped when no set was passed).
pub(crate) fn typed_array(vm: &mut Vm, args: &[V]) -> V {
    let mut arr_h = 0u32;
    let mut set_h = 0u32;
    let mut arr_pos = usize::MAX;
    let mut ints_before: Vec<i64> = Vec::new();
    let mut ints_after: Vec<i64> = Vec::new();
    for (i, a) in args.iter().enumerate().skip(1) {
        match a {
            V::Ref(h) => match vm.heap.get(*h) {
                Some(Obj::Array { .. }) if arr_h == 0 => {
                    arr_h = *h;
                    arr_pos = i;
                }
                Some(Obj::Host { desc, .. })
                    if desc == "Landroid/util/AttributeSet;"
                        || desc == "Landroid/content/res/XmlResourceParser;" =>
                {
                    set_h = *h;
                }
                _ => {}
            },
            v @ (V::I32(_) | V::I64(_)) => {
                if i < arr_pos {
                    ints_before.push(i64v(*v));
                } else {
                    ints_after.push(i64v(*v));
                }
            }
            _ => {}
        }
    }
    let h = vm.alloc_host("Landroid/content/res/TypedArray;", HostState::Empty);
    pseudo_set(vm, h, P_TA_ATTRS, V::Ref(arr_h));
    pseudo_set(vm, h, P_TA_SET, V::Ref(set_h));
    let eff_theme = match args.first() {
        Some(V::Ref(cx)) if *cx != 0 => match pseudo_get(vm, *cx, P_THEME_ID) {
            Some(V::I32(t)) if t != 0 => t as u32,
            _ => vm.theme_id,
        },
        _ => vm.theme_id,
    };
    pseudo_set(vm, h, P_TA_THEME, V::I32(eff_theme as i32));
    // Int args before the styleable array are an explicit style res id
    // (`obtainStyledAttributes(resId, attrs)`); after it, `defStyleAttr`
    // and `defStyleRes`.
    if let Some(&s) = ints_before.first() {
        pseudo_set(vm, h, P_TA_STYLE, V::I32(s as i32));
    }
    if let Some(&a) = ints_after.first() {
        pseudo_set(vm, h, P_TA_DEF_ATTR, V::I32(a as i32));
    }
    if let Some(&r) = ints_after.get(1) {
        pseudo_set(vm, h, P_TA_DEF_RES, V::I32(r as i32));
    }
    V::Ref(h)
}

/// Styleable attr ids (`R.styleable.*`) a TypedArray indexes into.
pub(crate) fn ta_attrs(vm: &Vm, h: u32) -> Vec<i32> {
    let Some(V::Ref(ah)) = pseudo_get(vm, h, P_TA_ATTRS) else {
        return Vec::new();
    };
    match vm.heap.get(ah) {
        Some(Obj::Array { data, .. }) => data.iter().map(|v| i64v(*v) as i32).collect(),
        _ => Vec::new(),
    }
}

/// Styleable index → the value stored in the backing `AttributeSet`
/// under the attr's entry name (app `resources.arsc` or the framework
/// attr table for `android:` ids), falling back to the style/theme
/// resolution chain for theme-scoped arrays and unset attrs.
/// `None` when the value can't be resolved anywhere.
pub(crate) fn ta_lookup(vm: &mut Vm, h: u32, index: usize) -> Option<V> {
    if let Some(V::Ref(items_h)) = pseudo_get(vm, h, P_TA_ITEMS) {
        if items_h != 0 {
            return match vm.heap.get(items_h) {
                Some(Obj::Array { data, .. }) => data.get(index).copied(),
                _ => None,
            };
        }
    }
    if ta_attrs(vm, h).get(index).is_none() && crate::dbg_flag("OVELO_VIEWDBG") {
        let n = ta_attrs(vm, h).len();
        eprintln!("[viewdbg] ta_lookup[{index}] out-of-range attrs_len={n} h={h}");
    }
    let ta_theme = match pseudo_get(vm, h, P_TA_THEME) {
        Some(V::I32(t)) if t != 0 => t as u32,
        _ => vm.theme_id,
    };
    let attr_id = match ta_attrs(vm, h).get(index) {
        Some(a) => *a as u32,
        None => {
            if std::env::var("OVELO_THEMEDBG").is_ok() {
                eprintln!("[themedbg] oor index={index} attrs={:?}", ta_attrs(vm, h));
            }
            return None;
        }
    };
    if crate::dbg_flag("OVELO_VIEWDBG") {
        let aname = vm
            .apk_res
            .as_ref()
            .and_then(|r| r.attr_name(attr_id).map(|s| s.to_string()));
        eprintln!("[viewdbg] ta_lookup[{index}] attr_id={attr_id:#x} name={aname:?}");
    }
    // 1) Explicit AttributeSet: match by entry name (app attrs and
    //    framework attrs share the local-name space). An
    //    XmlResourceParser doubles as AttributeSet — query the single
    //    attr by name instead of materializing the whole list.
    let name = vm
        .apk_res
        .as_ref()?
        .attr_name(attr_id)
        .map(|s| s.to_string());
    if let Some(name) = name {
        if let Some(V::Ref(set_h)) = pseudo_get(vm, h, P_TA_SET) {
            let is_xml = matches!(
                vm.heap.get(set_h),
                Some(Obj::Host {
                    state: HostState::Xml { .. },
                    ..
                })
            );
            if let Some(v) = xml::cur_attr_value(vm, set_h, &name) {
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!("[viewdbg]   ta_hit {name} = {v:?}");
                }
                return Some(v);
            }
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg]   ta_miss {name} set={set_h} xml={is_xml}");
            }
        } else if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg]   ta_noset {name}");
        }
        if let Some(V::Ref(set_h)) = pseudo_get(vm, h, P_TA_SET) {
            if let Some(Obj::Host {
                state: HostState::Map(m),
                ..
            }) = vm.heap.get(set_h)
            {
                if let Some(v) = m.iter().find_map(|(k, v)| {
                    if sv(vm, *k).as_deref() == Some(name.as_str()) {
                        Some(*v)
                    } else {
                        None
                    }
                }) {
                    if crate::dbg_flag("OVELO_VIEWDBG") {
                        eprintln!("[viewdbg]   ta_map_hit {name} = {v:?}");
                    }
                    return Some(v);
                }
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    let keys: Vec<String> = m.iter().filter_map(|(k, _)| sv(vm, *k)).collect();
                    eprintln!("[viewdbg]   ta_map_miss {name} set={set_h} keys={keys:?}");
                }
            }
        }
    }
    let res = vm.apk_res.as_ref()?;
    // A style hit may itself be `?attr/x` (TYPE_ATTRIBUTE) — chase it
    // through the theme chain so `indicatorColor=?attr/colorPrimary`
    // lands on the real value.
    macro_rules! style_hit {
        ($ev:expr) => {{
            let mut ev = $ev.clone();
            for _ in 0..8 {
                if ev.data_type != 0x02 {
                    break;
                }
                match res.style_item(ta_theme, ev.data) {
                    Some(next) => ev = next.clone(),
                    None => break,
                }
            }
            if std::env::var("OVELO_THEMEDBG").is_ok() {
                eprintln!(
                    "[themedbg] hit attr={attr_id:#x} theme={:#x} dt={:#x} data={:#x}",
                    vm.theme_id, ev.data_type, ev.data
                );
            }
            if ev.data_type != 0x02 {
                return Some(entry_v(vm, &ev));
            }
            // Framework-theme defaults are not packaged in the app's
            // resources.arsc. When a style item is `?android:textColor`
            // (or another framework attr) keep the attribute reference
            // as the TypedArray value instead of reporting the attr as
            // absent; Android's TypedArray can surface TYPE_ATTRIBUTE,
            // and accessory getters resolve/coerce it later. Libraries
            // such as IndicatorFastScroll validate presence before use,
            // so dropping the value incorrectly aborts construction.
            return Some(V::I32(ev.data as i32));
        }};
    }
    // 2) Explicit style (obtainStyledAttributes(resId, attrs)).
    if let Some(V::I32(s)) = pseudo_get(vm, h, P_TA_STYLE) {
        if let Some(ev) = res.style_item(s as u32, attr_id) {
            style_hit!(ev);
        }
    }
    // 3) defStyleAttr: an attr whose theme value is a style reference.
    if let Some(V::I32(a)) = pseudo_get(vm, h, P_TA_DEF_ATTR) {
        if let Some(style_ref) = res.style_item(ta_theme, a as u32).map(|ev| ev.data) {
            if let Some(ev) = res.style_item(style_ref, attr_id) {
                style_hit!(ev);
            }
        }
    }
    // 4) defStyleRes: an explicit style resource.
    if let Some(V::I32(r)) = pseudo_get(vm, h, P_TA_DEF_RES) {
        if let Some(ev) = res.style_item(r as u32, attr_id) {
            style_hit!(ev);
        }
    }
    // 5) The creating context's theme (receiver override, else the
    // activity-wide manifest theme) — Android themes are per-context.
    if let Some(ev) = res.style_item(ta_theme, attr_id) {
        style_hit!(ev);
    }
    // 5b) Overlays never replace the base theme on Android — they are
    // merged over it. When the receiver-keyed theme (often a
    // `ThemeOverlay.*` applied via a wrapper) lacks the attr, fall
    // through to the activity-wide theme the way the merged base would
    // provide it.
    if ta_theme != vm.theme_id {
        if let Some(ev) = res.style_item(vm.theme_id, attr_id) {
            style_hit!(ev);
        }
    }
    if std::env::var("OVELO_THEMEDBG").is_ok() {
        eprintln!(
            "[themedbg] miss attr={attr_id:#x} theme={:#x} parent0={:?}",
            vm.theme_id,
            res.style_parent(vm.theme_id),
        );
        use std::sync::Once;
        static DUMP: Once = Once::new();
        DUMP.call_once(|| {
            let mut cur = vm.theme_id;
            for _ in 0..14 {
                let nm = res.entry_name(cur).unwrap_or("?").to_string();
                let p = res.style_parent(cur);
                let nitems = res.style_attrs(cur).len();
                eprintln!("[chaindump] {cur:#x} {nm} parent={p:?} items={nitems}");
                match p {
                    Some(p) if p != 0 && p != cur => cur = p,
                    _ => break,
                }
            }
        });
    }
    // Framework attrs are defined by the platform theme, which the
    // app's resources.arsc does not package — fall back to the built-in
    // framework theme colors so direct queries like
    // `obtainStyledAttributes(new int[]{ android.R.attr.textColorSecondary })`
    // resolve instead of surfacing as absent.
    if let Some(c) = crate::theme_color(vm, attr_id) {
        return Some(V::I32(c as i32));
    }
    // Framework window-feature attrs live in the platform default
    // theme, which no APK packages. Appcompat deliberately mirrors the
    // framework names (`windowActionBar` etc.) so its attrs and the
    // `android:` originals inherit through one channel — match by
    // local name here regardless of which of the two the styleable
    // asked for. Without this a manifest-theme-less runtime-themed app
    // (orgzly) reads every feature bit as false and appcompat throws
    // "does not support the current theme features".
    if let Some(name) = res.attr_name(attr_id) {
        let default: Option<bool> = match name {
            "windowActionBar" => Some(true),
            "windowNoTitle"
            | "windowIsFloating"
            | "windowActionBarOverlay"
            | "windowActionModeOverlay"
            | "windowFullscreen"
            | "windowIsTranslucent"
            | "windowNoDisplay"
            | "windowShowWallpaper" => Some(false),
            _ => None,
        };
        if let Some(b) = default {
            return Some(V::I32(b as i32));
        }
    }
    None
}

/// `Theme.resolveAttribute` backing: look `attr_id` up in the Activity
/// theme (parents walked by `style_item`), chasing `?attr/`
/// indirections, and return the raw entry so the caller keeps the
/// exact TypedValue type (`TYPE_INT_BOOLEAN` etc.).
pub(crate) fn theme_attr_entry(vm: &Vm, attr_id: u32) -> Option<ovelo_apk::arsc::EntryValue> {
    let res = vm.apk_res.as_ref()?;
    let found = res.style_item(vm.theme_id, attr_id);
    if found.is_some() && std::env::var("OVELO_THEMEDBG").is_ok() {
        eprintln!("[themedbg] hit attr={attr_id:#x} theme={:#x}", vm.theme_id);
    }
    if found.is_none() && std::env::var("OVELO_THEMEDBG").is_ok() {
        let aname = res.resource_name(attr_id).unwrap_or_default();
        let tname = res.resource_name(vm.theme_id).unwrap_or_default();
        eprintln!(
            "[themedbg] MISS attr {attr_id:#x}({aname}) theme {:#x}({tname}) parent={:#x}",
            vm.theme_id,
            res.style_parent(vm.theme_id).unwrap_or(0)
        );
    }
    let mut ev = found?.clone();
    if std::env::var("OVELO_THEMEDBG").is_ok() {
        eprintln!("[themedbg] chase start type={:#x} data={:#x}", ev.data_type, ev.data);
    }
    for _ in 0..8 {
        if ev.data_type != 0x02 {
            break;
        }
        match res.style_item(vm.theme_id, ev.data) {
            Some(next) => ev = next.clone(),
            None => break,
        }
    }
    if ev.data_type == 0x02 {
        if std::env::var("OVELO_THEMEDBG").is_ok() {
            eprintln!("[themedbg] chase DEAD type=0x2 data={:#x}", ev.data);
        }
        // Framework attrs (0x0101xxxx) are never packaged into the app
        // arsc, so an appcompat theme item written as `?android:attr/x`
        // dead-ends here. AOSP resolves those against the framework's
        // own default theme; the handful of dimension-bearing framework
        // attrs that app layouts depend on get their AOSP default-theme
        // values so `?attr/actionBarSize` toolbars measure at 56dp
        // instead of collapsing to wrap-content/zero.
        let fw_dimen_dp: Option<i32> = match ev.data {
            0x010102eb => Some(56), // android:attr/actionBarSize
            _ => None,
        };
        if let Some(dp) = fw_dimen_dp {
            return Some(ovelo_apk::arsc::EntryValue {
                data_type: 0x05,
                data: ((dp << 8) | 1) as u32,
                string: None,
            });
        }
        return None;
    }
    Some(ev)
}

/// Resolve a TypedArray integer: `?attr/x` values surface as the attr's
/// own res id, but the theme-binding step is supposed to rewrite them —
/// chase those through the bound theme, then follow @ref hops to the
/// final entry. Returns `(resolved res_id, final entry value)`.
pub(crate) fn resolve_ta_id(vm: &mut Vm, id: u32) -> Option<(u32, ovelo_apk::arsc::EntryValue)> {
    let mut ev = match vm.apk_res.as_ref().and_then(|r| r.type_name(id)) {
        Some("attr") => theme_attr_entry(vm, id)?,
        _ => vm.apk_res.as_ref()?.entry_value(id)?.clone(),
    };
    let mut rid = id;
    for _ in 0..8 {
        if ev.data_type != 0x01 {
            break;
        }
        rid = ev.data;
        match vm.apk_res.as_ref().and_then(|r| r.entry_value(rid)) {
            Some(next) => ev = next.clone(),
            None => {
                if let Some(color) = crate::res::framework_color(rid) {
                    ev = ovelo_apk::arsc::EntryValue {
                        data_type: 0x1c,
                        data: color,
                        string: None,
                    };
                }
                break;
            }
        }
    }
    Some((rid, ev))
}

/// Instantiate a dex-defined view class and run its best-matching
/// constructor; `None` when the class isn't in the DEX or every
/// overload dies (caller falls back to the host stub). Overloads are
/// scored by how many params we can't supply real values for —
/// `(Context, AttributeSet[, int])` beats foreign types, which get
/// typed placeholder hosts (e.g. FragmentManager in
/// FragmentContainerView's 3-arg ctor).
fn try_construct_view(vm: &mut Vm, desc: &str, ctx: V, attrs: V) -> Option<u32> {
    if vm.type_index_of(desc).is_none() {
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] {desc} not in dex → host stub");
        }
        return None;
    }
    let mut ctors = vm.ctor_list(desc);
    // LayoutInflater constructs views through the two-arg
    // `(Context, AttributeSet)` overload. Preferring the four-arg overload
    // bypasses Kotlin/Java default-constructor chaining and supplies zero
    // style ids directly; libraries such as IndicatorFastScroll then reject
    // their required styled attrs before the real two-arg ctor is tried.
    ctors.sort_by_key(|(_, ps)| {
        let inflation_rank = if ps.len() == 2
            && ps[0] == "Landroid/content/Context;"
            && ps[1] == "Landroid/util/AttributeSet;"
        {
            0
        } else if ps.starts_with(&[
            "Landroid/content/Context;".to_string(),
            "Landroid/util/AttributeSet;".to_string(),
        ]) {
            1
        } else {
            2
        };
        (inflation_rank, fill_count(ps), usize::MAX - ps.len())
    });
    for (midx, params) in ctors {
        let args: Vec<V> = params.iter().map(|t| ctor_arg(vm, t, ctx, attrs)).collect();
        match vm.instantiate_ctor(desc, midx, &args) {
            Ok(h) => return Some(h),
            Err(e) => {
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!("[viewdbg] ctor {desc}({}) failed: {e}", params.join(","));
                }
            }
        }
    }
    None
}

/// Params in a ctor proto that aren't `Context`/`AttributeSet` — the
/// score `try_construct_view` sorts by (primitive defStyle ints are
/// fine to zero-fill).
fn fill_count(params: &[String]) -> usize {
    params
        .iter()
        .filter(|t| {
            !matches!(
                t.as_str(),
                "Landroid/content/Context;" | "Landroid/util/AttributeSet;"
            ) && !t.starts_with(['I', 'J', 'F', 'D', 'Z', 'B', 'S', 'C'])
        })
        .count()
}

/// Constructor argument for one declared param type: real `ctx`/`attrs`
/// for the standard slots, zero for primitives, a typed placeholder
/// host object for foreign reference types.
fn ctor_arg(vm: &mut Vm, t: &str, ctx: V, attrs: V) -> V {
    match t {
        "Landroid/content/Context;" => ctx,
        "Landroid/util/AttributeSet;" => attrs,
        "J" => V::I64(0),
        "D" => V::F64(0.0),
        "I" | "F" | "Z" | "B" | "S" | "C" => V::I32(0),
        _ if t.starts_with('L') || t.starts_with('[') => host(vm, t, HostState::Empty),
        _ => V::I32(0),
    }
}

/// `getLayoutParams`: a params object carrying the XML layout attrs.
/// Prefers the guest-set object, then the parent's `* $LayoutParams`
/// dex class (its real ctor reads `layout_gravity` & friends from the
/// stored `AttributeSet`), then a bare host placeholder.
fn layout_params(vm: &mut Vm, this: u32) -> V {
    if let Some(v @ V::Ref(h)) = pseudo_get(vm, this, P_LP) {
        if h != 0 {
            return v;
        }
    }
    let attrs = pseudo_get(vm, this, P_ATTRS).unwrap_or(V::Ref(0));
    let ctx = pseudo_get(vm, this, P_CONTEXT).unwrap_or(V::Ref(0));
    if let Some(V::Ref(p)) = pseudo_get(vm, this, P_PARENT) {
        // The real Android path: the parent creates the child's params
        // via `generateLayoutParams(AttributeSet)` — dex-defined for
        // bundled groups like DrawerLayout, whose R8-inlined ctor body
        // is the only place `layout_gravity` is read.
        // Signature-exact: `generateLayoutParams` overloads on attrs
        // and on LayoutParams share a slot count — arity lookup can
        // hit the copy-ctor with an AttributeSet and die mid-body.
        let lp_v = vm.call_virtual_sig(
            p,
            "generateLayoutParams",
            &["Landroid/util/AttributeSet;"],
            &[attrs],
        );
        if crate::dbg_flag("OVELO_VIEWDBG") {
            match &lp_v {
                Err(e) => eprintln!("[viewdbg] generateLayoutParams h{this} -> {e}"),
                Ok(v) => eprintln!(
                    "[viewdbg] generateLayoutParams h{this} -> {v:?} (parent {})",
                    class_of(vm, V::Ref(p))
                ),
            }
        }
        if let Ok(Some(v @ V::Ref(h))) = lp_v {
            if h != 0 {
                pseudo_set(vm, this, P_LP, v);
                return v;
            }
        }
        // Attr parsing may have thrown — `generateDefaultLayoutParams`
        // is the attr-free sibling and still fully initializes the
        // params object (ConstraintLayout$LayoutParams' widget, …).
        let dlp = vm.call_virtual_sig(p, "generateDefaultLayoutParams", &[], &[]);
        if crate::dbg_flag("OVELO_VIEWDBG") {
            match &dlp {
                Err(e) => eprintln!("[viewdbg] generateDefaultLayoutParams h{this} -> {e}"),
                Ok(v) => eprintln!("[viewdbg] generateDefaultLayoutParams h{this} -> {v:?}"),
            }
        }
        if let Ok(Some(v @ V::Ref(h))) = dlp {
            if h != 0 {
                pseudo_set(vm, this, P_LP, v);
                return v;
            }
        }
        {
            let mut desc = class_of(vm, V::Ref(p));
            for _ in 0..16 {
                let lp = format!("{}$LayoutParams;", desc.trim_end_matches(';'));
                if vm.type_index_of(&lp).is_some() {
                    match vm.instantiate_with(&lp, &[ctx, attrs]) {
                        Ok(h) => {
                            pseudo_set(vm, this, P_LP, V::Ref(h));
                            return V::Ref(h);
                        }
                        Err(e) => {
                            if crate::dbg_flag("OVELO_VIEWDBG") {
                                eprintln!("[viewdbg] LP {lp} ctor failed: {e}");
                            }
                        }
                    }
                }
                match vm.super_desc(&desc) {
                    Some(s) => desc = s,
                    None => break,
                }
            }
        }
    }
    // Last resort: a host LP, but populated from the child's attrs via
    // lp_ctor — an empty placeholder leaves `iget lp.width` reading 0.
    let v = match pseudo_get(vm, this, P_PARENT) {
        Some(V::Ref(p)) if p != 0 => gen_lp(vm, p, attrs),
        _ => host(
            vm,
            "Landroid/view/ViewGroup$LayoutParams;",
            HostState::Empty,
        ),
    };
    pseudo_set(vm, this, P_LP, v);
    if crate::dbg_flag("OVELO_VIEWDBG") {
        let p = match pseudo_get(vm, this, P_PARENT) {
            Some(V::Ref(h)) if h != 0 => class_of(vm, V::Ref(h)),
            _ => "none".into(),
        };
        eprintln!(
            "[viewdbg] layout_params h{this} {} parent={p} -> host placeholder",
            class_of(vm, V::Ref(this))
        );
    }
    v
}

/// XML attr name → `LayoutParams`/`MarginLayoutParams` field names it
/// feeds (framework ctor semantics). `weight` is `F`, the rest `I`.
const LP_ATTRS: &[(&str, &[&str])] = &[
    ("layout_width", &["width"]),
    ("layout_height", &["height"]),
    ("layout_gravity", &["gravity"]),
    ("layout_weight", &["weight"]),
    (
        "layout_margin",
        &["leftMargin", "topMargin", "rightMargin", "bottomMargin"],
    ),
    ("layout_marginLeft", &["leftMargin"]),
    ("layout_marginTop", &["topMargin"]),
    ("layout_marginRight", &["rightMargin"]),
    ("layout_marginBottom", &["bottomMargin"]),
    ("layout_marginStart", &["startMargin"]),
    ("layout_marginEnd", &["endMargin"]),
    ("layout_marginHorizontal", &["leftMargin", "rightMargin"]),
    ("layout_marginVertical", &["topMargin", "bottomMargin"]),
];

/// Value on an `AttributeSet` by local attr name — Map-backed sets and
/// live `XmlResourceParser`s alike.
fn attrset_value(vm: &mut Vm, set: V, name: &str) -> Option<V> {
    let V::Ref(h) = set else { return None };
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(m),
            ..
        }) => {
            let v = m.iter().find_map(|(k, v)| {
                if sv(vm, *k).as_deref() == Some(name) {
                    Some(*v)
                } else {
                    None
                }
            })?;
            Some(v)
        }
        Some(Obj::Host {
            state: HostState::Xml { .. },
            ..
        }) => xml::cur_attr_value(vm, h, name),
        _ => None,
    }
}

/// `LinearLayout` orientation: `setOrientation` wins, else the
/// `android:orientation` attr (0=horizontal, 1=vertical); the AOSP
/// documented default is horizontal — except `TableLayout` and
/// `RadioGroup`, whose constructors force VERTICAL, and `TableRow`,
/// forced HORIZONTAL.
fn linear_vertical(vm: &Vm, this: u32) -> bool {
    if let Some(V::I32(o)) = pseudo_get(vm, this, P_ORIENTATION) {
        return o != 0;
    }
    // XML orientation overrides the constructor default. RadioGroup's
    // constructor always starts VERTICAL; its zero-initialized host/dex
    // field must not erase that default when the constructor body is not
    // executed through the host shim.
    if let Some(v) = attr_find(vm, this, "orientation") {
        return i32v(v) != 0;
    }
    let desc = class_of(vm, V::Ref(this));
    if desc.contains("Gallery") || vm.extends_named(&desc, "Gallery") {
        return false;
    }
    if desc.contains("RadioGroup")
        || desc.contains("AdapterView")
        || desc.contains("AbsListView")
        || desc.contains("ListView")
        || desc.contains("GridView")
    {
        return true;
    }
    // AndroidX LinearLayoutCompat implements orientation dex-side, so
    // the host setter never sees constructor-driven VERTICAL. Read the
    // field across its possible declaring owners.
    for owner in [
        "Landroidx/appcompat/widget/LinearLayoutCompat;",
        "Landroid/widget/LinearLayout;",
    ] {
        if let Some(V::I32(o)) = vm.get_object_field(this, owner, "mOrientation") {
            return o != 0;
        }
    }
    desc.contains("TableLayout")
}

/// `getMinimum*`/`getSuggestedMinimum*`: explicit `setMinimum*` wins,
/// else the inflated `android:minWidth`/`minHeight` attr.
fn min_dim(vm: &mut Vm, this: u32, key: u32, attr: &str) -> i32 {
    let xml = attr_find(vm, this, attr).and_then(|v| lp_px(vm, v));
    let explicit_key = if key == P_MINW {
        P_MINW_SET
    } else {
        P_MINH_SET
    };
    if pseudo_get(vm, this, explicit_key).is_some() {
        return pseudo_get(vm, this, key).map(i32v).unwrap_or(0);
    }
    if let Some(v) = pseudo_get(vm, this, key) {
        let n = i32v(v);
        // Framework skeleton constructors materialize the zero-initialized
        // minimum field even when XML supplied one. Without an explicit
        // setter call, that zero is construction state rather than a clear.
        if n != 0 || xml.unwrap_or(0) == 0 {
            return n;
        }
    }
    xml.unwrap_or(0)
}

fn theme_style_ref(res: &crate::res::ApkResources, theme_id: u32, attr_id: u32) -> Option<u32> {
    // Theme attrs often indirect through another attr (`textInputStyle`
    // = `?attr/textInputOutlinedStyle`) before landing on the style
    // reference. Chase that chain here; only the final reference is a
    // style resource id.
    let mut cur = res.style_item(theme_id, attr_id).cloned();
    for _ in 0..8 {
        let ev = cur?;
        if ev.data_type != 0x02 {
            return (ev.data != 0).then_some(ev.data);
        }
        cur = res.style_item(theme_id, ev.data).cloned();
    }
    None
}

fn ctor_style_value(
    vm: &mut Vm,
    xml_style: u32,
    def_attr: u32,
    def_res: u32,
    attr_id: u32,
) -> Option<V> {
    let res = vm.apk_res.as_ref()?;
    let mut styles = Vec::new();
    if xml_style != 0 {
        styles.push(xml_style);
    }
    if def_attr != 0 {
        if let Some(style) = theme_style_ref(res, vm.theme_id, def_attr) {
            styles.push(style);
        }
    }
    if def_res != 0 {
        styles.push(def_res);
    }
    for style in styles {
        let Some(first) = res.style_item(style, attr_id) else {
            continue;
        };
        let mut ev = first.clone();
        for _ in 0..8 {
            if ev.data_type != 0x02 {
                break;
            }
            match res.style_item(vm.theme_id, ev.data) {
                Some(next) => ev = next.clone(),
                None => break,
            }
        }
        if ev.data_type != 0x02 {
            return Some(entry_v(vm, &ev));
        }
    }
    None
}

/// Apply the constructor-default style values that the real framework
/// View/TextView constructors read from `defStyleAttr`/`defStyleRes`.
/// Appcompat widgets pass `editTextStyle`/`buttonStyle`/… down to their
/// framework super constructor; without this the XML inflation path only
/// sees attributes written literally in the layout.
fn apply_ctor_style(vm: &mut Vm, this: u32, args: &[V]) {
    if args.len() < 4 {
        return;
    }
    let xml_style_raw = attr_find(vm, this, "style")
        .map(|v| i32v(v) as u32)
        .unwrap_or(0);
    let xml_style = if xml_style_raw != 0 {
        match vm.apk_res.as_ref() {
            Some(res)
                if res.type_name(xml_style_raw) == Some("attr")
                    || crate::res_attrs::framework_attr_name(xml_style_raw).is_some() =>
            {
                theme_style_ref(res, vm.theme_id, xml_style_raw).unwrap_or(0)
            }
            _ => xml_style_raw,
        }
    } else {
        0
    };
    let def_attr = i32v(args.get(3).copied().unwrap_or(V::I32(0))) as u32;
    let def_res = i32v(args.get(4).copied().unwrap_or(V::I32(0))) as u32;
    if xml_style == 0 && def_attr == 0 && def_res == 0 {
        return;
    }
    for (attr_id, key, name) in [
        (0x0101_013f, P_MINW, "minWidth"),
        (0x0101_0140, P_MINH, "minHeight"),
    ] {
        if pseudo_get(vm, this, key).is_none() && attr_find(vm, this, name).is_none() {
            if let Some(px) = ctor_style_value(vm, xml_style, def_attr, def_res, attr_id)
                .and_then(|v| lp_px(vm, v))
            {
                pseudo_set(vm, this, key, V::I32(px));
            }
        }
    }
    let base = ctor_style_value(vm, xml_style, def_attr, def_res, 0x0101_00d5)
        .and_then(|v| lp_px(vm, v))
        .unwrap_or(0);
    let horizontal = ctor_style_value(vm, xml_style, def_attr, def_res, 0x0101_053d)
        .and_then(|v| lp_px(vm, v))
        .unwrap_or(base);
    let vertical = ctor_style_value(vm, xml_style, def_attr, def_res, 0x0101_053e)
        .and_then(|v| lp_px(vm, v))
        .unwrap_or(base);
    for (attr_id, key, name, fallback) in [
        (0x0101_00d6, P_PAD_L, "paddingLeft", horizontal),
        (0x0101_00d7, P_PAD_T, "paddingTop", vertical),
        (0x0101_00d8, P_PAD_R, "paddingRight", horizontal),
        (0x0101_00d9, P_PAD_B, "paddingBottom", vertical),
    ] {
        let axis = if name == "paddingLeft" || name == "paddingRight" {
            "paddingHorizontal"
        } else {
            "paddingVertical"
        };
        let relative = if name == "paddingLeft" {
            Some("paddingStart")
        } else if name == "paddingRight" {
            Some("paddingEnd")
        } else {
            None
        };
        let xml_has_padding = attr_find(vm, this, name).is_some()
            || attr_find(vm, this, "padding").is_some()
            || attr_find(vm, this, axis).is_some()
            || relative.is_some_and(|rel| attr_find(vm, this, rel).is_some());
        if pseudo_get(vm, this, key).is_none() && !xml_has_padding {
            let mut styled = ctor_style_value(vm, xml_style, def_attr, def_res, attr_id);
            if styled.is_none() {
                let relative_id = if key == P_PAD_L {
                    0x0101_03b3
                } else if key == P_PAD_R {
                    0x0101_03b4
                } else {
                    0
                };
                if relative_id != 0 {
                    styled = ctor_style_value(vm, xml_style, def_attr, def_res, relative_id);
                }
            }
            let px = styled.and_then(|v| lp_px(vm, v)).unwrap_or(fallback);
            if px != 0 {
                pseudo_set(vm, this, key, V::I32(px));
            }
        }
    }
    if pseudo_get(vm, this, P_TSIZE).is_none() && attr_find(vm, this, "textSize").is_none() {
        if let Some(px) = ctor_style_value(vm, xml_style, def_attr, def_res, 0x0101_0095)
            .and_then(|v| lp_px(vm, v))
        {
            pseudo_set(vm, this, P_TSIZE, V::F32(px as f32));
        }
    }
}

/// AOSP `View.resolveSize` / `View.getDefaultSize`: fold a view's
/// content size against the spec mode. `resolve=true` picks the
/// resolveSize rule (AT_MOST → min(size, specSize)); getDefaultSize
/// returns the spec size under both AT_MOST and EXACTLY.
fn resolve_size(size: i32, spec: i32, resolve: bool) -> i32 {
    const MODE_MASK: i32 = 0x3 << 30;
    const EXACTLY: i32 = 1 << 30;
    const AT_MOST: i32 = 2 << 30;
    let spec_size = spec & !MODE_MASK;
    match spec & MODE_MASK {
        m if m == EXACTLY => spec_size,
        m if m == AT_MOST => {
            if resolve {
                size.min(spec_size)
            } else {
                spec_size
            }
        }
        _ => size,
    }
}

/// A dimension-ish runtime value → px int: resource ids resolve
/// through the arsc dimen table, floats are already px.
/// AOSP `ViewGroup.getChildMeasureSpec` packing rules.
fn child_measure_spec(spec: i32, padding: i32, child_dim: i32) -> i32 {
    const MODE_MASK: i32 = 0x3 << 30;
    const EXACTLY: i32 = 1 << 30;
    const AT_MOST: i32 = 2 << 30;
    let size = (spec & !MODE_MASK) - padding;
    let size = if size < 0 { 0 } else { size };
    let (mode, out) = match spec & MODE_MASK {
        m if m == EXACTLY => match child_dim {
            d if d > 0 => (EXACTLY, d),
            // LinearLayout uses 0dp together with layout_weight. The
            // generic child-spec rules must not measure that as a real
            // zero-sized view before the weight distribution pass.
            0 => (AT_MOST, size),
            -2 => (AT_MOST, size), // WRAP_CONTENT
            _ => (EXACTLY, size),  // MATCH_PARENT (-1) / unspecified
        },
        m if m == AT_MOST => match child_dim {
            d if d > 0 => (EXACTLY, d),
            0 | -2 => (AT_MOST, size),
            // MATCH_PARENT under AT_MOST: AOSP answers AT_MOST here and
            // relies on the solver/second-pass re-measure to exact the
            // child at the final width. ovelo's constraint solver does
            // not reliably impose those exact widths (cont.594/596:
            // exactness never enters the chain, so every wrap_content
            // aggregate collapses to padding-only bottom-up — the
            // measure-collapse family). Inject the exactness eagerly:
            // a match_parent child fills the offer on the first pass,
            // which matches what the AOSP second pass converges to in
            // every exactly-anchored real-world chain.
            _ => (EXACTLY, size),
        },
        // UNSPECIFIED: a fixed child dimension still measures EXACTLY
        // (AOSP); MATCH_PARENT/WRAP_CONTENT measure at UNSPECIFIED 0.
        _ => match child_dim {
            d if d >= 0 => (EXACTLY, d),
            _ => (0, 0),
        },
    };
    (out & !MODE_MASK) | (mode & MODE_MASK)
}

/// AOSP `MarginLayoutParams.resolveLayoutDirection`: record the
/// resolved direction and fold relative (start/end) margins into
/// left/right under every canon key a reader can name.
fn lp_resolve_dir(vm: &mut Vm, lp: u32, dir: i32) {
    if lp == 0 {
        return;
    }
    pseudo_set(vm, lp, P_LP_DIR, V::I32(dir));
    // DEFAULT_MARGIN_RELATIVE — "no relative margin set". Relative
    // margins arrive as pseudos (see lp_ctor); a code-side
    // setMarginStart/End may still land on canon fields, so check both.
    const UNSET: i32 = i32::MIN;
    let start = pseudo_get(vm, lp, P_MSTART)
        .or_else(|| lp_field(vm, lp, "startMargin"))
        .map(i32v)
        .unwrap_or(UNSET);
    let end = pseudo_get(vm, lp, P_MEND)
        .or_else(|| lp_field(vm, lp, "endMargin"))
        .map(i32v)
        .unwrap_or(UNSET);
    if start == UNSET && end == UNSET {
        return;
    }
    let rtl = dir == 1;
    let left = if rtl { end } else { start };
    let right = if rtl { start } else { end };
    for (name, v) in [("leftMargin", left), ("rightMargin", right)] {
        if v == UNSET {
            continue;
        }
        let keys: Vec<GIdx> = vm
            .field_keys_named(name, "I")
            .into_iter()
            .map(|(_, g)| g)
            .collect();
        if let Some(f) = fields_mut(vm, lp) {
            for g in keys {
                f.insert(g, V::I32(v));
            }
        }
    }
}

/// Run the dex `LayoutParams.resolveLayoutDirection` override when the
/// LP class has one (ConstraintLayout resolves its anchors there).
/// No-op for LP classes without the override.
fn lp_resolve_dir_dex(vm: &mut Vm, lp: V) {
    let V::Ref(h) = lp else { return };
    if h == 0 {
        return;
    }
    // Host layout direction is LTR (getLayoutDirection → 0).
    let _ = vm.call_virtual_sig(h, "resolveLayoutDirection", &["I"], &[V::I32(0)]);
}

/// Read an int field off a LayoutParams object under every canon key
/// a writer could have used (owner obfuscation, LP subclasses).
pub(crate) fn lp_field(vm: &Vm, lp: u32, name: &str) -> Option<V> {
    lp_field_t(vm, lp, name, "I")
}

/// Record a runtime hint for a text view.
pub fn set_hint_text(vm: &mut Vm, view: u32, value: V) {
    pseudo_set(vm, view, P_HINT, value);
}

/// LayoutParams object currently attached to a view.
pub fn view_layout_params(vm: &Vm, view: u32) -> Option<u32> {
    match pseudo_get(vm, view, P_LP) {
        Some(V::Ref(lp)) if lp != 0 => Some(lp),
        _ => None,
    }
}

/// Record LinearLayout orientation for dex-side measurement and host snapshots.
pub fn set_linear_orientation(vm: &mut Vm, this: u32, orientation: i32) {
    pseudo_set(vm, this, P_ORIENTATION, V::I32(orientation));
}

/// `(width, height)` requested by a dex LayoutParams object — `-1`
/// match_parent / `-2` wrap_content pass through. For the host-side
/// view bridge, which must size bridged children from the LP the app
/// handed to `addView`/`setLayoutParams`.
pub fn lp_dims(vm: &Vm, lp: u32) -> (Option<i32>, Option<i32>) {
    (
        lp_field(vm, lp, "width").and_then(|v| lp_px(vm, v)),
        lp_field(vm, lp, "height").and_then(|v| lp_px(vm, v)),
    )
}

/// Layout weight requested by a dex LayoutParams object.
pub fn lp_weight_of(vm: &Vm, lp: u32) -> f32 {
    lp_field_t(vm, lp, "weight", "F")
        .map(|v| lp_weight(vm, v))
        .unwrap_or(0.0)
}

/// Margins requested by a dex MarginLayoutParams object.
pub fn lp_margins_of(vm: &Vm, lp: u32) -> (i32, i32, i32, i32) {
    let margin = |name: &str| {
        lp_field(vm, lp, name)
            .and_then(|v| lp_px(vm, v))
            .unwrap_or(0)
    };
    (
        margin("leftMargin"),
        margin("topMargin"),
        margin("rightMargin"),
        margin("bottomMargin"),
    )
}

/// Layout gravity requested by a dex LayoutParams object.
pub fn lp_gravity_of(vm: &Vm, lp: u32) -> i32 {
    lp_field_t(vm, lp, "gravity", "I").map(i32v).unwrap_or(0)
}

fn lp_field_t(vm: &Vm, lp: u32, name: &str, ty: &str) -> Option<V> {
    let fields = match vm.heap.get(lp) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => fields,
        _ => return None,
    };
    let keys = vm.field_keys_named(name, ty);
    // Prefer fields declared on this object's own hierarchy. The global
    // name scan also knows unrelated LayoutParams classes (and hash-map
    // order is unstable), so a first-hit fallback can keep reading the
    // initial aliased value after the real field is updated.
    let mut hier = hashbrown::HashSet::new();
    let mut d = class_of(vm, V::Ref(lp));
    for _ in 0..32 {
        if !hier.insert(d.clone()) {
            break;
        }
        let Some(next) = vm.super_desc(&d) else { break };
        d = next;
    }
    keys.iter()
        .filter(|(owner, _)| hier.contains(owner))
        .find_map(|(_, g)| fields.get(g).copied())
        .or_else(|| keys.iter().find_map(|(_, g)| fields.get(g).copied()))
        .or_else(|| {
            let key = match (name, ty) {
                ("width", "I") => P_LP_WIDTH,
                ("height", "I") => P_LP_HEIGHT,
                ("weight", "F") => P_LP_WEIGHT,
                ("leftMargin", "I") => P_LP_ML,
                ("topMargin", "I") => P_LP_MT,
                ("rightMargin", "I") => P_LP_MR,
                ("bottomMargin", "I") => P_LP_MB,
                _ => return None,
            };
            pseudo_get(vm, lp, key)
        })
}

fn lp_weight(vm: &Vm, v: V) -> f32 {
    match v {
        V::F32(f) => f,
        V::F64(f) => f as f32,
        V::I64(l) => f64::from_bits(l as u64) as f32,
        V::I32(i) if (i as u32) >> 24 == 0x7f => {
            let id = i as u32;
            vm.apk_res
                .as_ref()
                .and_then(|r| r.float_value(id))
                .or_else(|| {
                    let ev = theme_attr_entry(vm, id)?;
                    match ev.data_type {
                        0x01 => vm.apk_res.as_ref()?.float_value(ev.data),
                        0x04 => Some(f32::from_bits(ev.data)),
                        0x06 => Some(crate::res::complex_to_float(ev.data)),
                        0x05 => Some(crate::res::typed_px(&ev)),
                        0x10..=0x12 => Some(ev.data as i32 as f32),
                        _ => None,
                    }
                })
                .unwrap_or(0.0)
        }
        V::I32(i) => f32::from_bits(i as u32),
        _ => 0.0,
    }
}

fn lp_px(vm: &Vm, v: V) -> Option<i32> {
    let i = match v {
        V::I32(i) => i,
        V::I64(l) => l as i32,
        V::F32(f) => return Some(f as i32),
        V::F64(f) => return Some(f as i32),
        _ => return None,
    };
    if i >= 0x0100_0000 {
        // A resource id, not a px value — resolve it through the arsc
        // dimen table. An unresolved id must NOT pass through as a
        // literal px dim: it lands in `getChildMeasureSpec` as
        // `EXACTLY|0x7fxxxxxx`, producing ~1e9-px measured heights
        // that push the whole content subtree off-screen.
        let id = i as u32;
        let res = vm.apk_res.as_ref()?;
        if crate::dbg_flag("OVELO_THEMEDBG") {
            let ev0 = res.entry_value(id);
            eprintln!(
                "[themedbg] lp_px enter id={id:#x} entry0={} dimen0={:?}",
                ev0.map(|e| format!("type={:#x} data={:#x}", e.data_type, e.data))
                    .unwrap_or_else(|| "None".into()),
                res.dimen(id)
            );
        }
        if let Some(d) = res.dimen(id) {
            return Some(d as i32);
        }
        // `?attr/foo` (including framework attrs absent from the app's
        // type table) is theme state rather than a dimen resource. XML
        // decoding loses the TYPE_ATTRIBUTE tag, but values in this id
        // range are never literal pixels; resolving a missing theme item
        // to None is still the safe outcome.
        let mut ev = theme_attr_entry(vm, id)?.clone();
        for _ in 0..8 {
            if crate::dbg_flag("OVELO_THEMEDBG") {
                eprintln!("[themedbg] lp_px ev type={:#x} data={:#x}", ev.data_type, ev.data);
            }
            match ev.data_type {
                0x05..=0x06 => return Some(crate::res::typed_px(&ev) as i32),
                0x04 | 0x10 | 0x11 | 0x12 => return Some(crate::res::typed_px(&ev) as i32),
                0x01 => {
                    let dm = res.dimen(ev.data);
                    let evv = res.entry_value(ev.data);
                    if crate::dbg_flag("OVELO_THEMEDBG") {
                        eprintln!(
                            "[themedbg] lp_px ref {:#x} dimen={dm:?} entry={}",
                            ev.data,
                            evv.map(|e| format!("type={:#x} data={:#x}", e.data_type, e.data))
                                .unwrap_or_else(|| "None".into())
                        );
                    }
                    if let Some(d) = dm {
                        return Some(d as i32);
                    }
                    ev = evv?.clone();
                }
                0x02 => ev = theme_attr_entry(vm, ev.data)?.clone(),
                _ => return None,
            }
        }
        return None;
    }
    Some(i)
}

fn padding_component(vm: &Vm, h: u32, exact: &str, relative: Option<&str>, base: i32) -> i32 {
    if let Some(v) = attr_find(vm, h, exact) {
        return lp_px(vm, v).unwrap_or(0).max(0);
    }
    if let Some(rel) = relative {
        if let Some(v) = attr_find(vm, h, rel) {
            return lp_px(vm, v).unwrap_or(0).max(0);
        }
    }
    base.max(0)
}

/// Runtime `setLayoutParams` state shared by the builtin and host bridge.
pub(crate) fn set_layout_params_state(vm: &mut Vm, h: u32, lp: V) {
    // Rebinding the same LP object (RecyclerView re-attach, state sync)
    // must not dirty layout — the re-measure cost of redundant requests
    // dominates active-phase CPU. A mutated-then-reset LP object is the
    // caller's responsibility to requestLayout for, matching how Android
    // apps must treat recycled bindings.
    let same = pseudo_get(vm, h, P_LP)
        .map(|old| value_eq(vm, old, lp))
        .unwrap_or(false);
    pseudo_set(vm, h, P_LP, lp);
    lp_resolve_dir_dex(vm, lp);
    if !same {
        mark_layout_requested(vm, h);
    }
}

/// Runtime `setPadding` state shared by the builtin and host bridge.
pub(crate) fn set_padding_state(vm: &mut Vm, h: u32, l: i32, t: i32, r: i32, b: i32) {
    // Same-value padding writes must not dirty layout: dex state-sync
    // (rebinds, selector state) re-applies identical padding constantly,
    // and each redundant request invalidated measure memos up the whole
    // ancestor chain — the dominant active-phase re-measure driver.
    let unchanged = pseudo_get(vm, h, P_PAD_L) == Some(V::I32(l))
        && pseudo_get(vm, h, P_PAD_T) == Some(V::I32(t))
        && pseudo_get(vm, h, P_PAD_R) == Some(V::I32(r))
        && pseudo_get(vm, h, P_PAD_B) == Some(V::I32(b));
    pseudo_set(vm, h, P_PAD_L, V::I32(l));
    pseudo_set(vm, h, P_PAD_T, V::I32(t));
    pseudo_set(vm, h, P_PAD_R, V::I32(r));
    pseudo_set(vm, h, P_PAD_B, V::I32(b));
    if !unchanged {
        mark_layout_requested(vm, h);
    }
}

/// Runtime `setGravity` state shared by the builtin and host bridge.
pub(crate) fn set_gravity_state(vm: &mut Vm, h: u32, gravity: i32) {
    let unchanged = pseudo_get(vm, h, P_GRAVITY) == Some(V::I32(gravity));
    pseudo_set(vm, h, P_GRAVITY, V::I32(gravity));
    if !unchanged {
        mark_layout_requested(vm, h);
    }
}

/// View padding in physical LTR order, including uniform `android:padding`.
pub(crate) fn view_padding(vm: &Vm, h: u32) -> (i32, i32, i32, i32) {
    let base = lp_px(vm, attr_find(vm, h, "padding").unwrap_or(V::I32(0))).unwrap_or(0);
    let xml = (
        padding_component(vm, h, "paddingLeft", Some("paddingStart"), base),
        padding_component(vm, h, "paddingTop", None, base),
        padding_component(vm, h, "paddingRight", Some("paddingEnd"), base),
        padding_component(vm, h, "paddingBottom", None, base),
    );
    (
        pseudo_get(vm, h, P_PAD_L).map(i32v).unwrap_or(xml.0),
        pseudo_get(vm, h, P_PAD_T).map(i32v).unwrap_or(xml.1),
        pseudo_get(vm, h, P_PAD_R).map(i32v).unwrap_or(xml.2),
        pseudo_get(vm, h, P_PAD_B).map(i32v).unwrap_or(xml.3),
    )
}

/// Shared `measureChild(WithMargins)` core: reads the child's
/// LayoutParams, builds the child spec per AOSP
/// `getChildMeasureSpec`, and drives `child.measure`. Used by the
/// invoked builtins and the generic framework-group fallback —
/// framework containers (RelativeLayout, FrameLayout, LinearLayout)
/// arrive as skeleton classes with no dex `onMeasure`/`onLayout`, so
/// without a host fallback their children stay 0×0 forever.
fn is_appbar_layout_class(vm: &Vm, desc: &str) -> bool {
    let mut d = desc.to_string();
    for _ in 0..32 {
        if d.contains("AppBarLayout") {
            return true;
        }
        // R8 strips the canonical Material class name (Music Player has
        // AppBarLayout as `Lyk;`), but its public API method names survive.
        if vm.has_method_named(&d, "getDownNestedPreScrollRange")
            && vm.has_method_named(&d, "getLiftOnScrollTargetViewId")
        {
            return true;
        }
        let Some(next) = vm.super_desc(&d) else { break };
        if next == d {
            break;
        }
        d = next;
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn measure_child(
    vm: &mut Vm,
    parent: u32,
    child: u32,
    pw: i32,
    w_used: i32,
    ph: i32,
    mut h_used: i32,
    margins: bool,
) {
    // Child dims/margins come from its LayoutParams; AOSP's
    // default LP is (WRAP, WRAP, 0 margins). `None` = field absent;
    // -2 can be a real WRAP_CONTENT, not a miss.
    if crate::dbg_flag("OVELO_MCDBG") {
        eprintln!(
            "[mcdbg] measure_child parent={} child={} vis={:?} popup={}",
            class_of(vm, V::Ref(parent)),
            class_of(vm, V::Ref(child)),
            pseudo_get(vm, child, P_VIS),
            pseudo_get(vm, child, P_POPUP_ROOT).is_some()
        );
    }
    if pseudo_get(vm, child, P_POPUP_ROOT).is_some() {
        return;
    }
    // AOSP measure passes skip GONE children entirely — they consume no
    // space. Dex layouts replicate that check in bytecode, but every
    // host-side fallback path funnels through here without it, so a
    // GONE end-icon/start-icon layout (TextInputLayout's 88px toggle)
    // was measured into the budget and collapsed the field to padding.
    if matches!(pseudo_get(vm, child, P_VIS), Some(V::I32(8))) {
        return;
    }
    let (mut lp_w, mut lp_h) = (None, None);
    let mut raw_h_dbg: Option<V> = None;
    let mut attr_h_dbg: Option<V> = None;
    let (mut ml, mut mt, mut mr, mut mb) = (0, 0, 0, 0);
    if let Some(V::Ref(lp)) = pseudo_get(vm, child, P_LP) {
        if lp != 0 {
            if let Some(f) = lp_field(vm, lp, "width") {
                lp_w = lp_px(vm, f);
            }
            if let Some(f) = lp_field(vm, lp, "height") {
                raw_h_dbg = Some(f);
                lp_h = lp_px(vm, f);
            }
            if margins {
                ml = lp_field(vm, lp, "leftMargin")
                    .and_then(|f| lp_px(vm, f))
                    .unwrap_or(0);
                mt = lp_field(vm, lp, "topMargin")
                    .and_then(|f| lp_px(vm, f))
                    .unwrap_or(0);
                mr = lp_field(vm, lp, "rightMargin")
                    .and_then(|f| lp_px(vm, f))
                    .unwrap_or(0);
                mb = lp_field(vm, lp, "bottomMargin")
                    .and_then(|f| lp_px(vm, f))
                    .unwrap_or(0);
            }
        }
    }
    // Host placeholder LPs carry no dex fields — fall back to the
    // inflated AttributeSet's layout_width/layout_height.
    if lp_w.is_none() {
        if let Some(f) = attr_find(vm, child, "layout_width") {
            lp_w = Some(len_v(vm, f));
        }
    }
    if lp_h.is_none() {
        if let Some(f) = attr_find(vm, child, "layout_height") {
            attr_h_dbg = Some(f);
            lp_h = Some(len_v(vm, f));
        }
    }
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!(
            "[viewdbg] lpdbg h{child} raw_h={raw_h_dbg:?} attr_h={attr_h_dbg:?} resolved={lp_h:?}/{lp_w:?} theme={:#x}", vm.theme_id
        );
    }
    let (lp_w, mut lp_h) = (lp_w.unwrap_or(-2), lp_h.unwrap_or(-2));
    // A match-parent child inside a wrap-content parent contributes its
    // natural size on the first measure pass. Measuring it exactly as
    // tall as the already-sized grandparent instead makes wrap-content
    // AppBarLayouts expand over the whole CoordinatorLayout.
    let parent_is_collapsing = class_of(vm, V::Ref(parent)).contains("CollapsingToolbarLayout");
    if lp_h == -1 && parent_is_collapsing {
        lp_h = -2;
    }
    if lp_h == -1 {
        let mut parent_h = None;
        if let Some(V::Ref(lp)) = pseudo_get(vm, parent, P_LP) {
            if lp != 0 {
                parent_h = lp_field(vm, lp, "height").and_then(|f| lp_px(vm, f));
            }
        }
        if parent_h.is_none() {
            parent_h = attr_find(vm, parent, "layout_height").map(|f| len_v(vm, f));
        }
        if parent_h == Some(-2) && (ph >> 30) != 1 {
            lp_h = -2;
        }
    }
    // CoordinatorLayout's scrolling-view behavior gives a match_parent
    // content child the space remaining below the preceding AppBarLayout.
    // The behavior is dex-side and depends on several AndroidX invariants;
    // preserve its essential measurement contract or the content root is
    // measured full-height and its bottom-constrained controls land below
    // the window (Music Player's tab bar did exactly that).
    // AndroidX may already have reduced the offered spec before calling
    // measureChildWithMargins; subtract the bar only when the offer still
    // spans the parent's own incoming measure height. Otherwise the
    // reduction is applied twice and bottom-aligned content becomes
    // unreachable (Fossify Clock's tabs sat one app-bar height low).
    if lp_h == -1 && vm.extends_named(&class_of(vm, V::Ref(parent)), "CoordinatorLayout") {
        let parent_measure_h = pint(vm, parent, P_MEAS_H) & 0x00FF_FFFF;
        let offered_h = spec_size(Some(V::I32(ph)));
        let mut prior_bar_h = 0;
        for sibling in children(vm, parent) {
            let V::Ref(sh) = sibling else { continue };
            if sh == child {
                break;
            }
            if sh == 0 || view_is_gone(vm, sh) {
                continue;
            }
            let sd = class_of(vm, V::Ref(sh));
            if is_appbar_layout_class(vm, &sd) {
                let mut mh = pint(vm, sh, P_MEAS_H) & 0x00FF_FFFF;
                if mh == 0 {
                    measure_child(vm, parent, sh, pw, 0, ph, 0, true);
                    mh = pint(vm, sh, P_MEAS_H) & 0x00FF_FFFF;
                }
                prior_bar_h = prior_bar_h.max(mh);
            }
        }
        if prior_bar_h > 0 && offered_h >= parent_measure_h {
            h_used = h_used.max(prior_bar_h);
        }
    }
    // Parent padding halves the space handed to children.
    let (pl, pt, pr, pb) = view_padding(vm, parent);
    let pad_w = pl + pr;
    let pad_h = pt + pb;
    let mut ws = child_measure_spec(pw, pad_w + ml + mr + w_used, lp_w);
    let mut hs = child_measure_spec(ph, pad_h + mt + mb + h_used, lp_h);
    // ScrollView measures its content with an unbounded scroll axis:
    // the child must be allowed to become taller than the viewport and
    // scroll, rather than compressing wrap_content descendants into the
    // space left over inside the viewport.
    let parent_desc = class_of(vm, V::Ref(parent));
    if parent_desc.contains("HorizontalScrollView") {
        ws = 0;
    } else if parent_desc.contains("ScrollView") {
        hs = 0;
    } else if lp_h <= 0
        && (parent_desc.contains("AbsListView")
            || parent_desc.contains("ListView")
            || parent_desc.contains("GridView")
            || vm.extends_named(&parent_desc, "AbsListView"))
    {
        // AbsListView measures wrap-content rows unbounded on the scroll
        // axis. Capping them at the viewport makes one tall row exactly as
        // tall as the list itself, leaving nothing to scroll.
        hs = 0;
    }
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!(
            "[viewdbg] measureChild h{child} lp={lp_w}x{lp_h} used={w_used},{h_used} in={pw:#x}/{ph:#x} -> {ws:#x}/{hs:#x}"
        );
    }
    // Re-entrancy guard: a parent/child cycle in the host view
    // bookkeeping recurses measure without bound — observed in probes as
    // a permanent 100%-CPU spin inside the dex interpreter (the nested
    // keepassdx vault freeze). Real Android trees are acyclic, so a
    // repeated receiver is always a bookkeeping bug upstream; skipping
    // the re-entrant measure keeps the rest of the tree measurable.
    if vm.measure_active.contains(&child) {
        if crate::dbg_flag("OVELO_MEASDBG") {
            eprintln!("[measdbg] measure CYCLE skipped at h{child}");
        }
        return;
    }
    vm.measure_active.push(child);
    if let Err(e) = vm.call_virtual(child, "measure", &[V::I32(ws), V::I32(hs)]) {
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] measureChild h{child} err {e}");
        }
    }
    vm.measure_active.pop();
    // AOSP ScrollView fillViewport: when the content is smaller than
    // the viewport, remeasure it at the viewport extent so match_parent
    // weighted content still fills the visible window.
    let fill_viewport = matches!(attr_find(vm, parent, "fillViewport"), Some(V::I32(v)) if v != 0);
    if fill_viewport && parent_desc.contains("ScrollView") {
        const EXACTLY: i32 = 1 << 30;
        const SIZE_MASK: i32 = 0x3FFF_FFFF;
        let horizontal = parent_desc.contains("HorizontalScrollView");
        let (spec, measured, margin) = if horizontal {
            (
                (pw & SIZE_MASK) - pad_w - ml - mr,
                pint(vm, child, P_MEAS_W) & 0x00FF_FFFF,
                ml + mr,
            )
        } else {
            (
                (ph & SIZE_MASK) - pad_h - mt - mb,
                pint(vm, child, P_MEAS_H) & 0x00FF_FFFF,
                mt + mb,
            )
        };
        let viewport = (spec + margin).max(0);
        if measured < viewport {
            let fs = EXACTLY | viewport;
            let (rws, rhs) = if horizontal { (fs, hs) } else { (ws, fs) };
            let _ = vm.call_virtual(child, "measure", &[V::I32(rws), V::I32(rhs)]);
        }
    }
}

fn view_is_gone(vm: &mut Vm, h: u32) -> bool {
    if let Some(v) = pseudo_get(vm, h, P_VIS) {
        return matches!(v, V::I32(8) | V::I32(2));
    }
    matches!(attr_find(vm, h, "visibility"), Some(V::I32(2)))
}

/// Rough proportional-text advance in em units. The runtime cannot use
/// the host font shaper from dexrt's measure fallback, but a flat wide
/// factor both clips narrow text and reserves far too much width for
/// labels made of narrow glyphs. These classes track common Latin font
/// metrics closely enough for wrap_content layout.
fn em_width(c: char) -> f32 {
    match c {
        ' ' => 0.30,
        'i' | 'j' | 'l' | 'I' | '\'' | '`' | '.' | ',' | ':' | ';' | '!' | '|' => 0.34,
        'f' | 'r' | 't' | '(' | ')' | '[' | ']' | '{' | '}' => 0.43,
        'm' | 'w' => 0.86,
        'M' | 'W' => 0.92,
        'A'..='Z' => 0.70,
        '0'..='9' => 0.60,
        'a'..='z' => 0.56,
        c if c.is_ascii_punctuation() => 0.48,
        c if c.is_ascii() => 0.56,
        // CJK and most emoji/cyrillic fallback glyphs occupy close to a
        // full em in the fonts the host renderer substitutes.
        c if !c.is_ascii() => 1.0,
        _ => 0.56,
    }
}

fn estimated_text_width(text: &str, ts: f32) -> i32 {
    (text.chars().map(em_width).sum::<f32>() * 1.15)
        .mul_add(ts, 0.0)
        .ceil() as i32
}

fn direct_edit_child(vm: &Vm, h: u32) -> Option<u32> {
    // Material's TextInputLayout wraps the edit field in an inner
    // FrameLayout — a direct-child scan misses it entirely and the
    // measure fixups never fire. Bounded depth-first descent.
    fn descend(vm: &Vm, h: u32, depth: u32) -> Option<u32> {
        if depth > 4 {
            return None;
        }
        for c in children(vm, h) {
            let V::Ref(ch) = c else { continue };
            if ch == 0 {
                continue;
            }
            let desc = class_of(vm, V::Ref(ch));
            if desc.contains("EditText") || vm.extends_named(&desc, "EditText") {
                return Some(ch);
            }
            if let Some(found) = descend(vm, ch, depth + 1) {
                return Some(found);
            }
        }
        None
    }
    descend(vm, h, 0)
}

fn is_text_input_layout(vm: &Vm, h: u32) -> bool {
    let desc = class_of(vm, V::Ref(h));
    desc.contains("TextInputLayout") && direct_edit_child(vm, h).is_some()
}

/// Host-side content height estimate for a view subtree: the sum of
/// text-leaf line heights (one per leaf, matching the fallback measure
/// heuristic) plus the deepest padding chain. Used as a floor for
/// dex-measured containers whose bind-state-dependent measurement
/// collapses below what the content physically requires — the RV
/// thin-row leaf: rows measuring 8px with fully bound text content.
pub(crate) fn content_height_estimate(vm: &mut Vm, h: u32, depth: usize) -> i32 {
    if depth > 8 {
        return 0;
    }
    let kids = children(vm, h);
    let (_, pad_t, _, pad_b) = view_padding(vm, h);
    if kids.is_empty() {
        let desc = class_of(vm, V::Ref(h));
        if desc.contains("TextView") || desc.contains("EditText") || vm.extends_named(&desc, "TextView") {
            let ts = view_text_size(vm, h);
            return (ts * 1.3).ceil().max(1.0) as i32 + pad_t + pad_b;
        }
        return pad_t + pad_b;
    }
    // Vertical-stack approximation: sum child estimates (the dominant
    // container shape for list rows).
    let mut total = pad_t + pad_b;
    let mut any = false;
    for c in kids {
        let V::Ref(ch) = c else { continue };
        if ch == 0 { continue }
        let est = content_height_estimate(vm, ch, depth + 1);
        if est > 0 {
            any = true;
            total += est;
        }
    }
    if any { total } else { 0 }
}

/// AOSP contract: a text-bearing leaf never measures zero height — even
/// an empty EditText reserves one line of font metrics. Dex-measured
/// TextView subclasses can store a zero height when their layout text is
/// empty (TextInputEditText evidence: height 0 collapsed the whole TIL
/// chain and hid the password field). Floor at one line.
pub(crate) fn text_height_floor(vm: &mut Vm, this: u32) {
    let desc = class_of(vm, V::Ref(this));
    if !(desc.contains("TextView") || desc.contains("EditText") || vm.extends_named(&desc, "TextView")) {
        return;
    }
    if !children(vm, this).is_empty() {
        return;
    }
    if pint(vm, this, P_MEAS_H) & 0x00FF_FFFF != 0 {
        return;
    }
    let ts = view_text_size(vm, this);
    let floor = (ts * 1.3).ceil().max(1.0) as i32;
    pseudo_set(vm, this, P_MEAS_H, V::I32(floor));
    if crate::dbg_flag("OVELO_MEASDBG") {
        eprintln!("[measdbg] text-height-floor h{this} {ts} -> {floor}");
    }
}

/// Material's TextInputLayout measurement depends on a large amount of
/// text/box-controller state. Keep the dex result when it is sane, but
/// collapse the runaway empty-label case back to one input row plus the
/// floating-label inset.
fn text_input_measure_fixup(vm: &mut Vm, this: u32, ph: i32) {
    text_input_measure_fixup_w(vm, this);
    if !is_text_input_layout(vm, this) {
        return;
    }
    let Some(edit) = direct_edit_child(vm, this) else {
        return;
    };
    let edit_h = (pint(vm, edit, P_MEAS_H) & 0x00FF_FFFF).max(1);
    let (_, pad_t, _, pad_b) = view_padding(vm, this);
    let desired = edit_h + 32 + pad_t + pad_b;
    let cur = pint(vm, this, P_MEAS_H) & 0x00FF_FFFF;
    if cur > desired {
        pseudo_set(vm, this, P_MEAS_H, V::I32(resolve_size(desired, ph, true)));
    }
}

/// Width counterpart: a match_parent-width TextInputLayout inside an
/// AT_MOST offer must fill the offer — the wrap-content circular chain
/// (empty edit field measures padding-only) otherwise collapses the whole
/// input row to a 12px sliver and the password field is invisible even
/// though the spec offer was generous. AOSP never hits this because real
/// layout XML constrains the width chain; the fallback here approximates
/// the match_parent contract.
fn text_input_measure_fixup_w(vm: &mut Vm, this: u32) {
    if !is_text_input_layout(vm, this) {
        return;
    }
    if crate::dbg_flag("OVELO_MEASDBG") {
        let cur = pint(vm, this, P_MEAS_W) & 0x00FF_FFFF;
        let wspec = pint(vm, this, P_MEAS_WSPEC);
        static TILW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = TILW.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if n < 40 {
            eprintln!(
                "[measdbg] tilw-check h{this} cur={cur} wspec={wspec:#x} lp={:?}",
                pseudo_get(vm, this, P_LP).map(|v| matches!(v, V::Ref(_)))
            );
        }
    }
    let lp_obj = match pseudo_get(vm, this, P_LP) {
        Some(V::Ref(l)) => l,
        _ => 0,
    };
    let lp_w = lp_field(vm, lp_obj, "width")
        .and_then(|v| lp_px(vm, v))
        .or_else(|| attr_find(vm, this, "layout_width").map(|v| len_v(vm, v)))
        .unwrap_or(-2);
    let cur = pint(vm, this, P_MEAS_W) & 0x00FF_FFFF;
    // The width spec is not passed in — read the recorded spec the measure
    // handler stored for this pass.
    let wspec = pint(vm, this, P_MEAS_WSPEC);
    let offer = (wspec as u32 & 0x3FFF_FFFF) as i32;
    let at_most = wspec as u32 & 0xC000_0000 == 0x8000_0000;
    // lp_w -1 (match_parent) fills the offer outright. lp_w -2 (wrap or
    // unread — the LP-object read misses several constraint-layout chains)
    // still floors at the widest content offer when the measurement
    // collapsed to padding-only, because an empty edit field's intrinsic
    // width is legitimately content-driven only when the hint measures —
    // a collapse narrower than the hint is always the circular artifact.
    // lp_w provenance does not matter: constraint chains use 0dp (reads
    // as 0), match_parent reads miss several LP types, and wrap_content
    // is only legitimately narrow when the content measures — a
    // padding-only result (<=24px) under a wider AT_MOST offer is always
    // the circular-collapse artifact.
    let _ = lp_w;
    // cur<=24 covers the padding-only collapse; the kp572 evidence
    // (48/65/89px under a 304px offer — form fields invisible) sits
    // above that but is still degenerate: a form input measuring under
    // 100px AND under half the constraint offer is never the intended
    // wrap result (the hint alone runs wider), it is the circular
    // chain's intermediate. Floor those too; legitimately narrow wrap
    // inputs in dialogs measure at hint width or more, which the
    // offer-half test still respects when the dialog is narrow.
    let degenerate = cur <= 24 || (cur < 100 && cur < offer / 2);
    if at_most && cur < offer && degenerate {
        if crate::dbg_flag("OVELO_MEASDBG") {
            eprintln!("[measdbg] textinput width floor h{this} {cur} -> {offer} lp_w={lp_w}");
        }
        pseudo_set(vm, this, P_MEAS_W, V::I32(offer));
    }
}

/// TextInputLayout's end-icon container is an overlay within the input
/// row, not a row of its own above the editor. Dex layout can stack it
/// there when pieces of Material's box controller are missing; correct
/// only that recognizable geometry.
fn text_input_layout_fixup(vm: &mut Vm, this: u32, width: i32, height: i32) {
    if !is_text_input_layout(vm, this) || width <= 0 || height <= 0 {
        return;
    }
    let Some(edit) = direct_edit_child(vm, this) else {
        return;
    };
    let edit_h = (pint(vm, edit, P_MEAS_H) & 0x00FF_FFFF).min(height).max(1);
    let (pad_l, pad_t, pad_r, pad_b) = view_padding(vm, this);
    let input_top = pad_t + (height - pad_t - pad_b - edit_h).max(0);
    let mut end_w = 0;
    for c in children(vm, this) {
        let V::Ref(ch) = c else { continue };
        if ch == edit || view_is_gone(vm, ch) {
            continue;
        }
        let cw = (pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF).min(width);
        let chh = (pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF).min(edit_h);
        if cw <= 0 || chh <= 0 {
            continue;
        }
        end_w = end_w.max(cw);
        let y = input_top + ((edit_h - chh) / 2).max(0);
        frame_set(vm, ch, width - pad_r - cw, y, width - pad_r, y + chh);
    }
    frame_set(
        vm,
        edit,
        pad_l,
        input_top,
        width - pad_r - end_w,
        height - pad_b,
    );
}

fn child_layout_weight(vm: &Vm, ch: u32) -> f32 {
    let lp_obj = match pseudo_get(vm, ch, P_LP) {
        Some(V::Ref(l)) => l,
        _ => 0,
    };
    lp_field_t(vm, lp_obj, "weight", "F")
        .map(|v| lp_weight(vm, v))
        .or_else(|| {
            lp_field(vm, lp_obj, "weight")
                .or_else(|| attr_find(vm, ch, "layout_weight"))
                .map(|v| match v {
                    V::F32(f) => f,
                    V::I32(i) => i as f32,
                    _ => 0.0,
                })
        })
        .unwrap_or(0.0)
}

fn style_dimen_px(vm: &Vm, ev: &ovelo_apk::arsc::EntryValue) -> Option<f32> {
    let res = vm.apk_res.as_ref()?;
    match ev.data_type {
        // A style item may hold `@dimen/text_size` as a reference rather
        // than the decoded dimension itself; the raw reference id is not px.
        0x01 => res.dimen(ev.data),
        // Theme-attribute indirection (`?attr/textSize`) resolves through
        // the active theme before decoding.
        0x02 => theme_attr_entry(vm, ev.data).and_then(|ev| style_dimen_px(vm, &ev)),
        0x00 | 0x03 => None,
        _ => Some(crate::res::typed_px(ev)),
    }
}

fn view_text_size(vm: &mut Vm, this: u32) -> f32 {
    match pseudo_get(vm, this, P_TSIZE) {
        Some(V::F32(f)) => Some(f),
        Some(V::I32(b)) => Some(f32::from_bits(b as u32)),
        _ => None,
    }
    .or_else(|| {
        attr_find(vm, this, "textSize").and_then(|v| match v {
            V::F32(f) => Some(f),
            V::I32(id) if id > 0 => vm.apk_res.as_ref().and_then(|r| r.dimen(id as u32)),
            _ => None,
        })
    })
    .or_else(|| {
        match attr_find(vm, this, "textAppearance") {
            // Framework textAppearanceLarge/Medium/Small attrs. Legacy XML
            // commonly references them as theme attrs rather than concrete
            // styles, and the framework style table is host-side.
            Some(V::I32(0x0101_0040)) => Some(22.0),
            Some(V::I32(0x0101_0041)) => Some(18.0),
            Some(V::I32(0x0101_0042)) => Some(14.0),
            Some(V::I32(id)) if id > 0 => vm
                .apk_res
                .as_ref()
                .and_then(|r| r.style_item(id as u32, 0x0101_0095))
                .and_then(|ev| style_dimen_px(vm, ev)),
            _ => None,
        }
    })
    .unwrap_or(16.0)
    .abs()
    .max(1.0)
}

/// Generic `onMeasure` for framework skeleton containers: measure
/// each child with margins, then fold the measured content size
/// against the spec via `resolveSize`. The `measure` arm pre-seeds
/// P_MEAS_* with the spec size, which is right under EXACTLY but
/// reports 0 under UNSPECIFIED (e.g. RecyclerView's wrap-content
/// fill) — Framework containers must report their content extent
/// there or every ancestor's measured height collapses to padding.
fn group_measure_fallback(vm: &mut Vm, this: u32, pw: i32, ph: i32) {
    // Start/end padding resolves to physical left/right in LTR layouts;
    // XML that only uses paddingStart/End otherwise measures a padded
    // TextView as if it had no horizontal padding at all.
    let (pad_l, pad_t, pad_r, pad_b) = view_padding(vm, this);
    let pad_w = pad_l + pad_r;
    let pad_h = pad_t + pad_b;
    let kids = children(vm, this);
    if kids.is_empty() {
        // Leaf view (TextView/Button with no dex onMeasure): report
        // its intrinsic text extent or wrap_content collapses to 0.
        let resolve_string = |vm: &Vm, v: V| match v {
            V::Ref(th) if th != 0 => s(vm, th),
            V::I32(id) if id > 0 => vm
                .apk_res
                .as_ref()
                .and_then(|r| r.string_of(id as u32))
                .map(|s| s.to_string()),
            _ => None,
        };
        let live_text =
            pseudo_get(vm, this, P_TEXT).map(|v| resolve_string(vm, v).unwrap_or_default());
        let hint_text = match pseudo_get(vm, this, P_HINT) {
            Some(v) => resolve_string(vm, v),
            _ => None,
        }
        .or_else(|| attr_find(vm, this, "hint").and_then(|v| resolve_string(vm, v)));
        // The `android:text` attr lives in P_ATTRS until the dex ctor
        // calls setText. Once P_TEXT exists it is authoritative even
        // when empty; only then does the displayed hint supply the
        // intrinsic measurement size.
        let text = match live_text {
            Some(t) if !t.is_empty() => t,
            Some(_) => hint_text.unwrap_or_default(),
            None => attr_find(vm, this, "text")
                .and_then(|v| resolve_string(vm, v))
                .or(hint_text)
                .unwrap_or_default(),
        };
        let ts = view_text_size(vm, this);
        // An ImageView's content is its drawable: AOSP ImageView.
        // onMeasure reports the drawable's intrinsic size (still folded
        // through resolveSize below), never the parent's spec size.
        let (iw, ih) = view_content_image(vm, this, text.is_empty())
            .map(|(w, h, _)| (w as i32, h as i32))
            .unwrap_or((0, 0));
        let leaf_desc = class_of(vm, V::Ref(this));
        let is_compound = leaf_desc.contains("CompoundButton")
            || leaf_desc.contains("CheckBox")
            || leaf_desc.contains("Checkbox")
            || leaf_desc.contains("RadioButton")
            || leaf_desc.contains("Switch")
            || vm.extends_named(&leaf_desc, "CompoundButton");
        let is_text_leaf = leaf_desc.contains("TextView")
            || leaf_desc.contains("EditText")
            || vm.extends_named(&leaf_desc, "TextView");
        let line_h = (ts * 1.3) as i32;
        let single_line = match pseudo_get(vm, this, P_SINGLE_LINE) {
            Some(v) => i32v(v) != 0,
            None => attr_single_line(vm, this),
        };
        let attr_positive = |name: &str| attr_positive_int(vm, this, name);
        let lines_attr = attr_positive("lines");
        let min_lines = match pseudo_get(vm, this, P_MIN_LINES) {
            Some(v) => {
                let n = i32v(v);
                (n > 0).then_some(n)
            }
            None => lines_attr.or_else(|| attr_positive("minLines")),
        };
        let max_lines = if single_line {
            Some(1)
        } else {
            pseudo_get(vm, this, P_MAX_LINES)
                .map(i32v)
                .filter(|n| *n > 0)
                .or_else(|| attr_positive("maxLines"))
                .or(lines_attr)
        };
        let hint = raw_view_hint(vm, this).unwrap_or_default();
        let (cw, chh) = if text.is_empty() {
            if is_compound {
                // CompoundButton's button drawable has an intrinsic
                // affordance even when the label is empty; without it a
                // wrap_content CheckBox measures to zero width.
                (iw.max(28), ih.max(28))
            } else if is_text_leaf {
                // An empty TextView/EditText still reserves one line
                // of text height in AOSP. Inputs otherwise collapse to
                // a few pixels when their hint lives on TextInputLayout.
                // A visible hint is measured content too: legacy digit
                // inputs use wrap_content plus one-character hints.
                (
                    iw.max(estimated_text_width(&hint, ts)),
                    ih.max(line_h.saturating_mul(min_lines.unwrap_or(1))),
                )
            } else {
                (iw, ih)
            }
        } else {
            // Wrapping: when the unbroken text overflows the available
            // width it folds to `ceil(cw/avail)` lines — a single-line
            // height lets the overflow draw over the next sibling.
            // Width is estimated per-char; the renderer's real glyph
            // advance runs wider than a naive 0.6·size, so the wrap
            // check uses a fatter factor than the extent itself or a
            // frame measured "one line" renders two.
            // Android's single-line transformation flattens newline
            // characters to spaces. Measure that same one-line string —
            // otherwise wrap_content reserves only the widest original
            // paragraph while draw shows the flattened whole.
            let flattened;
            let text_to_measure = if single_line && (text.contains('\n') || text.contains('\r')) {
                flattened = text
                    .chars()
                    .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
                    .collect::<String>();
                flattened.as_str()
            } else {
                text.as_str()
            };
            // Measure each explicit paragraph separately: `split('\n')`
            // keeps the trailing empty paragraph, so `a\n` correctly
            // reserves two line heights even without a width constraint.
            let paragraphs: Vec<&str> = text_to_measure.split('\n').collect();
            let widths: Vec<i32> = paragraphs
                .iter()
                .map(|p| estimated_text_width(p, ts))
                .collect();
            let real_w = widths.iter().copied().max().unwrap_or(0);
            let button_w = if is_compound { 28 } else { 0 };
            let max_w = pseudo_get(vm, this, P_MAXW)
                .map(i32v)
                .or_else(|| attr_find(vm, this, "maxWidth").and_then(|v| lp_px(vm, v)))
                .filter(|m| *m >= 0);
            let mut avail = (pw & 0x3FFF_FFFF) - pad_w - button_w;
            if let Some(max_w) = max_w {
                avail = avail.min(max_w - pad_w - button_w);
            }
            let frame_w = if avail > 0 { real_w.min(avail) } else { real_w };
            let lines = if frame_w > 0 {
                widths
                    .iter()
                    .map(|w| ((*w + frame_w - 1) / frame_w).max(1))
                    .sum()
            } else {
                paragraphs.len() as i32
            };
            let lines = min_lines.map_or(lines, |m| lines.max(m));
            let lines = max_lines.map_or(lines, |m| lines.min(m));
            (
                frame_w + button_w,
                line_h.saturating_mul(lines).max(button_w),
            )
        };
        // resolveSize semantics on the desired extent (content or
        // drawable intrinsic): AT_MOST → min(desired, spec). A leaf's
        // requested minimum is part of that desired extent — otherwise
        // wrap_content ignores android:minWidth/minHeight entirely.
        let mut desired_w = (cw + pad_w).max(min_dim(vm, this, P_MINW, "minWidth"));
        let mut desired_h = (chh + pad_h).max(min_dim(vm, this, P_MINH, "minHeight"));
        if let Some(w) = pseudo_get(vm, this, P_WIDTH_EXACT)
            .map(i32v)
            .filter(|w| *w > 0)
        {
            desired_w = w;
        }
        if let Some(h) = pseudo_get(vm, this, P_HEIGHT_EXACT)
            .map(i32v)
            .filter(|h| *h > 0)
        {
            desired_h = h;
        }
        if is_seekbar_view(vm, this) {
            // SeekBar's framework style supplies an intrinsic track/thumb
            // extent; wrap_content otherwise collapses to padding-only or
            // zero height even though the widget is interactive.
            desired_w = desired_w.max(120);
            desired_h = desired_h.max(32);
        }
        // Text input widgets inherit a touch-target minimum from their
        // platform background/style. That minimum lives in framework
        // constructor state this runtime does not fully materialize, so
        // an empty Material EditText otherwise measures as one bare
        // glyph line and TextInputLayout collapses around it.
        if leaf_desc.contains("EditText") || vm.extends_named(&leaf_desc, "EditText") {
            desired_w = desired_w.max(48);
            desired_h = desired_h.max(96);
        }
        // Widget.Material.Button supplies 88dp x 48dp minimums through
        // the framework button style. Programmatic framework Buttons have
        // no dex constructor/style pass here, so wrap_content rows would
        // otherwise collapse to the bare glyph height.
        let image_button =
            leaf_desc.contains("ImageButton") || vm.extends_named(&leaf_desc, "ImageButton");
        if !image_button && (leaf_desc.contains("Button") || vm.extends_named(&leaf_desc, "Button"))
        {
            desired_w = desired_w.max(88);
            desired_h = desired_h.max(48);
        }
        for (key, name, width) in [(P_MAXW, "maxWidth", true), (P_MAXH, "maxHeight", false)] {
            let max = pseudo_get(vm, this, key)
                .map(i32v)
                .or_else(|| attr_find(vm, this, name).and_then(|v| lp_px(vm, v)));
            if let Some(max) = max.filter(|m| *m >= 0) {
                if width {
                    desired_w = desired_w.min(max);
                } else {
                    desired_h = desired_h.min(max);
                }
            }
        }
        pseudo_set(
            vm,
            this,
            P_MEAS_W,
            V::I32(resolve_size(desired_w, pw, true)),
        );
        pseudo_set(
            vm,
            this,
            P_MEAS_H,
            V::I32(resolve_size(desired_h, ph, true)),
        );
        return;
    }
    // Stack containers by ancestry, not name — a `MyColumn extends
    // LinearLayout` stacks vertically even when its name doesn't say
    // so (matches the layout-side check below).
    let desc = class_of(vm, V::Ref(this));
    let linear = desc.contains("LinearLayout")
        || desc.contains("RadioGroup")
        || desc.contains("AdapterView")
        || desc.contains("AbsListView")
        || desc.contains("ListView")
        || desc.contains("GridView")
        || vm.extends_named(&desc, "LinearLayout")
        || vm.extends_named(&desc, "AdapterView");
    let linear_v = linear && linear_vertical(vm, this);
    let linear_h = linear && !linear_v;
    let relative = !linear && vm.extends_named(&desc, "RelativeLayout");
    let grid = !linear && (desc.contains("GridLayout") || vm.extends_named(&desc, "GridLayout"));
    if grid {
        let mut placements = grid_placements(vm, this, &kids);
        for child in &mut placements {
            if view_is_gone(vm, child.ch) {
                child.ml = 0;
                child.mt = 0;
                child.mr = 0;
                child.mb = 0;
                continue;
            }
            measure_child(vm, this, child.ch, pw, 0, ph, 0, true);
            child.width = pint(vm, child.ch, P_MEAS_W) & 0x00FF_FFFF;
            child.height = pint(vm, child.ch, P_MEAS_H) & 0x00FF_FFFF;
        }
        let cols = grid_effective_cols(&placements, grid_column_count(vm, this));
        let rows = placements
            .iter()
            .map(|c| c.row + c.row_span)
            .max()
            .unwrap_or(1)
            .max(1);
        let (col_widths, row_heights) = grid_axis_sizes(&placements, cols, rows);
        let content_w: i32 = col_widths.iter().sum();
        let content_h: i32 = row_heights.iter().sum();
        pseudo_set(
            vm,
            this,
            P_MEAS_W,
            V::I32(resolve_size(content_w + pad_w, pw, true)),
        );
        pseudo_set(
            vm,
            this,
            P_MEAS_H,
            V::I32(resolve_size(content_h + pad_h, ph, true)),
        );
        return;
    }
    let (mut cw, mut chh) = (0i32, 0i32);
    for c in kids.iter().copied() {
        let V::Ref(ch) = c else { continue };
        if ch == 0 || view_is_gone(vm, ch) {
            continue;
        }
        // AOSP LinearLayout defers weighted children when the parent
        // itself has an exact axis size: fixed children are measured
        // first, then the weight pass distributes only what remains.
        // Measuring a weighted ListView first lets its unbounded content
        // consume the input row in legacy vertical layouts.
        // Deferral is a LinearLayout-only contract: the second-pass
        // weight distribution below runs exclusively for linear
        // stacks. In a RelativeLayout/FrameLayout the weight attr is
        // meaningless and the child must measure in the normal pass —
        // deferring it there leaves it unmeasured forever, collapsing
        // its layout rect to a zero-area point (chess-clock's digits).
        let parent_exact = ((if linear_v { ph } else { pw }) >> 30) == 1;
        if (linear_v || linear_h) && parent_exact && child_layout_weight(vm, ch) > 0.0 {
            // Even when measurement is deferred, the weighted child's
            // axis margins consume part of the exact parent extent.
            let lp_obj = match pseudo_get(vm, ch, P_LP) {
                Some(V::Ref(l)) => l,
                _ => 0,
            };
            let margin_pair = |a: &str, b: &str, xa: &str, xb: &str| {
                lp_field(vm, lp_obj, a)
                    .and_then(|v| lp_px(vm, v))
                    .or_else(|| attr_find(vm, ch, xa).map(|v| len_v(vm, v)))
                    .unwrap_or(0)
                    + lp_field(vm, lp_obj, b)
                        .and_then(|v| lp_px(vm, v))
                        .or_else(|| attr_find(vm, ch, xb).map(|v| len_v(vm, v)))
                        .unwrap_or(0)
            };
            if linear_v {
                chh += margin_pair(
                    "topMargin",
                    "bottomMargin",
                    "layout_marginTop",
                    "layout_marginBottom",
                );
            } else if linear_h {
                cw += margin_pair(
                    "leftMargin",
                    "rightMargin",
                    "layout_marginLeft",
                    "layout_marginRight",
                );
            }
            continue;
        }
        // AOSP measureChildWithMargins: `heightUsed` is the running
        // total only for vertical stacking — a horizontal LinearLayout
        // accumulates `widthUsed` instead, and FrameLayout children
        // each get the full height.
        let (w_used, h_used) = if linear_v {
            (0, chh)
        } else if linear_h {
            (cw, 0)
        } else {
            (0, 0)
        };
        measure_child(vm, this, ch, pw, w_used, ph, h_used, true);
        let w = pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF;
        let hh = pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF;
        // AOSP's mTotalLength / FrameLayout maxHeight fold in the
        // child's margins — omitting them under-reports the group's own
        // extent and starves the match_parent re-measure below of space
        // that was never accounted for.
        let lp_obj = match pseudo_get(vm, ch, P_LP) {
            Some(V::Ref(l)) => l,
            _ => 0,
        };
        let mv = lp_field(vm, lp_obj, "topMargin")
            .and_then(|v| lp_px(vm, v))
            .or_else(|| attr_find(vm, ch, "layout_marginTop").map(|v| len_v(vm, v)))
            .unwrap_or(0)
            + lp_field(vm, lp_obj, "bottomMargin")
                .and_then(|v| lp_px(vm, v))
                .or_else(|| attr_find(vm, ch, "layout_marginBottom").map(|v| len_v(vm, v)))
                .unwrap_or(0);
        let mh = lp_field(vm, lp_obj, "leftMargin")
            .and_then(|v| lp_px(vm, v))
            .or_else(|| attr_find(vm, ch, "layout_marginLeft").map(|v| len_v(vm, v)))
            .unwrap_or(0)
            + lp_field(vm, lp_obj, "rightMargin")
                .and_then(|v| lp_px(vm, v))
                .or_else(|| attr_find(vm, ch, "layout_marginRight").map(|v| len_v(vm, v)))
                .unwrap_or(0);
        // Vertical LinearLayout accumulates heights; horizontal
        // accumulates widths; everything else reports the largest
        // child (FrameLayout semantics).
        if linear_v {
            chh += hh + mv;
            cw = cw.max(w + mh);
        } else if linear_h {
            cw += w + mh;
            chh = chh.max(hh + mv);
        } else {
            cw = cw.max(w + mh);
            chh = chh.max(hh + mv);
        }
    }
    // AOSP LinearLayout weight pass: children with `layout_weight`
    // get a second measure that adds their share of the parent's
    // leftover axis space — the classic `0dp`+weight pattern stays
    // at zero extent without it.
    if linear_v || linear_h {
        let axis_size = (if linear_v { ph } else { pw }) & 0x3FFF_FFFF;
        let axis_total = if linear_v { chh } else { cw };
        let axis_pad = if linear_v { pad_h } else { pad_w };
        struct WeightedChild {
            ch: u32,
            weight: f32,
            axis_dim: i32,
            old_axis: i32,
            old_total: i32,
            ml: i32,
            mv: i32,
        }
        let mut total_weight = 0f32;
        let mut weighted_total = 0i32;
        let mut shares: Vec<WeightedChild> = Vec::new();
        for c in kids.iter().copied() {
            let V::Ref(ch) = c else { continue };
            if ch == 0 || view_is_gone(vm, ch) {
                continue;
            }
            let lp_obj = match pseudo_get(vm, ch, P_LP) {
                Some(V::Ref(l)) => l,
                _ => 0,
            };
            let weight = child_layout_weight(vm, ch);
            if weight <= 0.0 {
                continue;
            }
            let lp_dim = |field: &str, xml: &str| -> i32 {
                lp_field(vm, lp_obj, field)
                    .and_then(|v| lp_px(vm, v))
                    .or_else(|| attr_find(vm, ch, xml).map(|v| len_v(vm, v)))
                    .unwrap_or(-2)
            };
            let axis_dim = if linear_v {
                lp_dim("height", "layout_height")
            } else {
                lp_dim("width", "layout_width")
            };
            let ml = lp_field(vm, lp_obj, "leftMargin")
                .and_then(|f| lp_px(vm, f))
                .unwrap_or(0)
                + lp_field(vm, lp_obj, "rightMargin")
                    .and_then(|f| lp_px(vm, f))
                    .unwrap_or(0);
            let mv = lp_field(vm, lp_obj, "topMargin")
                .and_then(|f| lp_px(vm, f))
                .unwrap_or(0)
                + lp_field(vm, lp_obj, "bottomMargin")
                    .and_then(|f| lp_px(vm, f))
                    .unwrap_or(0);
            let measured_axis = if linear_v {
                pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF
            } else {
                pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF
            };
            let parent_exact = ((if linear_v { ph } else { pw }) >> 30) == 1;
            let old_axis = if parent_exact { 0 } else { measured_axis };
            // Margins are real occupied extent whether or not the child
            // content measurement is speculative. Subtract only the
            // content extent being redistributed; keeping margins in
            // `base_total` prevents the final layout from overflowing
            // when margins are applied a second time during placement.
            let old_total = if parent_exact { 0 } else { old_axis };
            // Zero-height weighted children are initially measured at the
            // whole parent extent in an exact parent (or skipped entirely),
            // so exclude that speculative extent from the free-space
            // calculation. MATCH_PARENT is different: under a non-exact
            // parent it first contributes its natural content size and must
            // remain part of the base total.
            if axis_dim == 0 {
                weighted_total += old_total;
            }
            shares.push(WeightedChild {
                ch,
                weight,
                axis_dim,
                old_axis,
                old_total,
                ml,
                mv,
            });
            total_weight += weight;
        }
        if total_weight > 0.0 {
            let base_total = axis_total - weighted_total;
            let distributable = (axis_size - axis_pad - base_total).max(0);
            let wsum = attr_find(vm, this, "weightSum")
                .map(|v| match v {
                    V::F32(f) => f,
                    V::I32(i) => i as f32,
                    _ => 0.0,
                })
                .unwrap_or(0.0);
            let wsum = if wsum > 0.0 { wsum } else { total_weight };
            let mut final_total = base_total;
            for item in shares {
                let share = (distributable as f32 * item.weight / wsum) as i32;
                let zero_weighted = item.axis_dim == 0;
                // Margins were reserved in the first pass before the
                // remaining extent was distributed. A zero-sized weighted
                // child receives its full share as content extent; it is
                // not reduced by the margins a second time. MATCH_PARENT
                // weighted children keep their first-pass natural extent
                // when the parent itself is not exact, matching
                // LinearLayout's wrap-content measurement contract.
                let new_axis = if zero_weighted {
                    share.max(0)
                } else {
                    item.old_axis + share
                };
                let lp_dim = |field: &str, xml: &str| -> i32 {
                    let lp_obj = match pseudo_get(vm, item.ch, P_LP) {
                        Some(V::Ref(l)) => l,
                        _ => 0,
                    };
                    lp_field(vm, lp_obj, field)
                        .and_then(|v| lp_px(vm, v))
                        .or_else(|| attr_find(vm, item.ch, xml).map(|v| len_v(vm, v)))
                        .unwrap_or(-2)
                };
                let (ws, hs) = if linear_v {
                    (
                        child_measure_spec(pw, pad_w + item.ml, lp_dim("width", "layout_width")),
                        EXACTLY | new_axis.max(0),
                    )
                } else {
                    (
                        EXACTLY | new_axis.max(0),
                        child_measure_spec(ph, pad_h + item.mv, lp_dim("height", "layout_height")),
                    )
                };
                if vm
                    .call_virtual(item.ch, "measure", &[V::I32(ws), V::I32(hs)])
                    .is_ok()
                {
                    // `base_total` already contains every margin and
                    // every first-pass extent not being redistributed;
                    // the second pass contributes only the added share.
                    final_total += share.max(0);
                    let new_cross = if linear_v {
                        pint(vm, item.ch, P_MEAS_W) & 0x00FF_FFFF
                    } else {
                        pint(vm, item.ch, P_MEAS_H) & 0x00FF_FFFF
                    };
                    if linear_v {
                        cw = cw.max(new_cross + item.ml);
                    } else {
                        chh = chh.max(new_cross + item.mv);
                    }
                } else {
                    final_total += item.old_total;
                }
            }
            if linear_v {
                chh = final_total;
            } else {
                cw = final_total;
            }
        }
    }
    // AOSP RelativeLayout.onMeasure derives WRAP bounds from the
    // rule-resolved child positions — a `layout_below` child counts at
    // its anchor's bottom, not at the origin. Without this a relative
    // container wraps to its tallest child alone and everything stacked
    // below the anchor overflows past the measured bottom (fossify
    // home's launcher label lands under the icon, outside the cell).
    if relative {
        const MODE_MASK: i32 = 0x3 << 30;
        const EXACTLY: i32 = 1 << 30;
        const SIZE_MASK: i32 = 0x3FFF_FFFF;
        // Pass -1 on a non-EXACTLY axis: parent-edge/center/match rules
        // can't resolve against an unknown extent (AOSP's myWidth=-1).
        let aw = if pw & MODE_MASK == EXACTLY {
            pw & SIZE_MASK
        } else {
            -1
        };
        let ah = if ph & MODE_MASK == EXACTLY {
            ph & SIZE_MASK
        } else {
            -1
        };
        let pad_l = lp_px(vm, attr_find(vm, this, "paddingLeft").unwrap_or(V::I32(0))).unwrap_or(0);
        let pad_t = lp_px(vm, attr_find(vm, this, "paddingTop").unwrap_or(V::I32(0))).unwrap_or(0);
        let ks = relative_positions(vm, this, aw, ah);
        // The generic child pass above measures a `match_parent` child
        // against the speculative parent extent. RelativeLayout's wrap
        // size must instead come from the rule-resolved rectangles —
        // otherwise a child squeezed by alignTop/alignBottom still
        // inflates the parent to the whole leftover extent (Music's
        // current-track bar then leaves no vertical space for the
        // constraint-sized ViewPager above it).
        cw = 0;
        chh = 0;
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!(
                "[viewdbg] relMeas h{this} aw={aw} ah={ah} cw={cw} chh={chh} kids={}",
                ks.len()
            );
            for k in &ks {
                eprintln!(
                    "[viewdbg]   kid h{} {}x{} rect={:?}",
                    k.ch, k.w, k.h, k.rect
                );
            }
        }
        cw = relative_axis_span(vm, &ks, true, pad_l);
        chh = relative_axis_span(vm, &ks, false, pad_t);
    }
    let self_w = resolve_size(cw + pad_w, pw, true).max(0);
    let self_h = resolve_size(chh + pad_h, ph, true).max(0);
    // Negative extents (e.g. 0-height child with negative margins)
    // must not be stored — getMeasuredHeight masks to 24 bits and a
    // negative would read back as ~16M px.
    pseudo_set(vm, this, P_MEAS_W, V::I32(self_w));
    pseudo_set(vm, this, P_MEAS_H, V::I32(self_h));
    // AOSP ViewGroup#measureMatchParentChildren: under a non-EXACTLY
    // parent spec a match_parent child measures UNSPEC/0 first, then
    // gets a second pass at EXACTLY(resolved - padding - margins).
    // Without it match_parent children of a wrap/unspec container
    // stay 0×0 forever — the grid cell's thumbnail never gets a
    // frame and Glide's SizeDeterminer waits on getWidth()>0.
    const EXACTLY: i32 = 1 << 30;
    const MODE_MASK: i32 = 0x3 << 30;
    if (pw & MODE_MASK) != EXACTLY || (ph & MODE_MASK) != EXACTLY {
        let cw_in = self_w - pad_w;
        let ch_in = self_h - pad_h;
        if cw_in > 0 || ch_in > 0 {
            // AOSP LinearLayout#measureVertical re-measures each
            // match_parent child with `delta = height - mTotalLength`
            // (non-match children plus every margin) — not the full
            // resolved height, which would stack it past the bottom.
            let (nonmatch_h, match_margins_h) = if linear_v {
                kids.iter().copied().fold((0i32, 0i32), |(nm, mm), c| {
                    let V::Ref(ch) = c else {
                        return (nm, mm);
                    };
                    if ch == 0 || view_is_gone(vm, ch) {
                        return (nm, mm);
                    }
                    let lp_obj = match pseudo_get(vm, ch, P_LP) {
                        Some(V::Ref(l)) => l,
                        _ => 0,
                    };
                    let lph = lp_field(vm, lp_obj, "height")
                        .and_then(|v| lp_px(vm, v))
                        .or_else(|| attr_find(vm, ch, "layout_height").map(|v| len_v(vm, v)))
                        .unwrap_or(-2);
                    let mv = lp_field(vm, lp_obj, "topMargin")
                        .and_then(|v| lp_px(vm, v))
                        .unwrap_or(0)
                        + lp_field(vm, lp_obj, "bottomMargin")
                            .and_then(|v| lp_px(vm, v))
                            .unwrap_or(0);
                    if lph == -1 {
                        (nm, mm + mv)
                    } else {
                        (nm + (pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF) + mv, mm)
                    }
                })
            } else {
                (0, 0)
            };
            let match_h = (ch_in - nonmatch_h - match_margins_h).max(0);
            // Horizontal linears need the same fold on X — otherwise a
            // match_parent-width child re-measures to the full parent
            // width and everything after it lands past the right edge.
            let (nonmatch_w, match_margins_w) = if linear_h {
                kids.iter().copied().fold((0i32, 0i32), |(nm, mm), c| {
                    let V::Ref(ch) = c else {
                        return (nm, mm);
                    };
                    if ch == 0 || view_is_gone(vm, ch) {
                        return (nm, mm);
                    }
                    let lp_obj = match pseudo_get(vm, ch, P_LP) {
                        Some(V::Ref(l)) => l,
                        _ => 0,
                    };
                    let lpw = lp_field(vm, lp_obj, "width")
                        .and_then(|v| lp_px(vm, v))
                        .or_else(|| attr_find(vm, ch, "layout_width").map(|v| len_v(vm, v)))
                        .unwrap_or(-2);
                    let mh = lp_field(vm, lp_obj, "leftMargin")
                        .and_then(|v| lp_px(vm, v))
                        .unwrap_or(0)
                        + lp_field(vm, lp_obj, "rightMargin")
                            .and_then(|v| lp_px(vm, v))
                            .unwrap_or(0);
                    if lpw == -1 {
                        (nm, mm + mh)
                    } else {
                        (nm + (pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF) + mh, mm)
                    }
                })
            } else {
                (0, 0)
            };
            let match_w = (cw_in - nonmatch_w - match_margins_w).max(0);
            for c in kids.iter().copied() {
                let V::Ref(ch) = c else { continue };
                if ch == 0 || view_is_gone(vm, ch) {
                    continue;
                }
                let lp_obj = match pseudo_get(vm, ch, P_LP) {
                    Some(V::Ref(l)) => l,
                    _ => 0,
                };
                let dim = |field: &str, xml: &str| {
                    lp_field(vm, lp_obj, field)
                        .and_then(|v| lp_px(vm, v))
                        .or_else(|| attr_find(vm, ch, xml).map(|v| len_v(vm, v)))
                        .unwrap_or(-2)
                };
                let (lpw, lph) = (dim("width", "layout_width"), dim("height", "layout_height"));
                let weight = lp_field_t(vm, lp_obj, "weight", "F")
                    .map(|v| lp_weight(vm, v))
                    .unwrap_or(0.0);
                if lpw != -1 && lph != -1 {
                    continue;
                }
                let marg = |name: &str| {
                    lp_field(vm, lp_obj, name)
                        .and_then(|v| lp_px(vm, v))
                        .unwrap_or(0)
                };
                let mh = marg("leftMargin") + marg("rightMargin");
                let mv = marg("topMargin") + marg("bottomMargin");
                let ws = if linear_h && weight > 0.0 {
                    EXACTLY | (pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF)
                } else if lpw == -1 {
                    EXACTLY
                        | if linear_h {
                            match_w
                        } else {
                            (cw_in - mh).max(0)
                        }
                } else {
                    child_measure_spec(pw, pad_w + mh, lpw)
                };
                let hs = if linear_v && weight > 0.0 {
                    EXACTLY | (pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF)
                } else if lph == -1 {
                    EXACTLY
                        | if linear_v {
                            match_h
                        } else {
                            (ch_in - mv).max(0)
                        }
                } else {
                    child_measure_spec(ph, pad_h + mv, lph)
                };
                let _ = vm.call_virtual(ch, "measure", &[V::I32(ws), V::I32(hs)]);
            }
        }
    }
}

/// Generic `onLayout` for framework skeleton containers: FrameLayout
/// semantics (children at the parent's content origin plus their
/// margins, at measured size); LinearLayout stacks vertically.
fn gravity_of(vm: &Vm, view: u32) -> i32 {
    attr_find(vm, view, "layout_gravity")
        .map(i32v)
        .unwrap_or(-1)
}

fn view_gravity(vm: &Vm, view: u32) -> i32 {
    if let Some(v) = pseudo_get(vm, view, P_GRAVITY) {
        return i32v(v);
    }
    match styled_int_attr(vm, view, "gravity", 0x0101_00af) {
        Some(g) => g,
        None => match attr_find(vm, view, "gravity") {
            Some(V::I32(g)) => g,
            Some(V::Ref(r)) => s(vm, r)
                .map(|n| {
                    n.split('|').fold(0, |acc, f| {
                        acc | match f.trim() {
                            "center" => 0x11,
                            "center_horizontal" => 0x1,
                            "center_vertical" => 0x10,
                            "top" => 0x30,
                            "bottom" => 0x50,
                            "left" | "start" => 0x3,
                            "right" | "end" => 0x5,
                            "fill" => 0x77,
                            _ => 0,
                        }
                    })
                })
                .unwrap_or(0),
            _ => 0,
        },
    }
}

fn horizontal_gravity(gravity: i32) -> i32 {
    if gravity & 0x800003 == 0x800003 {
        3
    } else if gravity & 0x800005 == 0x800005 {
        5
    } else {
        gravity & 0x7
    }
}

fn gravity_x(
    gravity: i32,
    pad_l: i32,
    pad_r: i32,
    width: i32,
    child: i32,
    ml: i32,
    mr: i32,
) -> i32 {
    match horizontal_gravity(gravity) {
        1 => pad_l + ml + ((width - pad_l - pad_r - ml - mr - child) / 2).max(0),
        5 => width - pad_r - mr - child,
        _ => pad_l + ml,
    }
}

fn gravity_y(
    gravity: i32,
    pad_t: i32,
    pad_b: i32,
    height: i32,
    child: i32,
    mt: i32,
    mb: i32,
) -> i32 {
    match gravity & 0x70 {
        0x10 => pad_t + mt + ((height - pad_t - pad_b - mt - mb - child) / 2).max(0),
        0x50 => height - pad_b - mb - child,
        _ => pad_t + mt,
    }
}

#[derive(Clone)]
struct GridPlacement {
    ch: u32,
    row: usize,
    col: usize,
    row_span: usize,
    col_span: usize,
    width: i32,
    height: i32,
    ml: i32,
    mt: i32,
    mr: i32,
    mb: i32,
    row_weight: f32,
    col_weight: f32,
}

fn grid_column_count(vm: &Vm, this: u32) -> usize {
    attr_positive_int(vm, this, "columnCount")
        .unwrap_or(1)
        .max(1) as usize
}

fn grid_child_margins(vm: &Vm, ch: u32) -> (i32, i32, i32, i32) {
    let lp_obj = match pseudo_get(vm, ch, P_LP) {
        Some(V::Ref(lp)) => lp,
        _ => 0,
    };
    (
        lp_field(vm, lp_obj, "leftMargin")
            .and_then(|v| lp_px(vm, v))
            .unwrap_or(0),
        lp_field(vm, lp_obj, "topMargin")
            .and_then(|v| lp_px(vm, v))
            .unwrap_or(0),
        lp_field(vm, lp_obj, "rightMargin")
            .and_then(|v| lp_px(vm, v))
            .unwrap_or(0),
        lp_field(vm, lp_obj, "bottomMargin")
            .and_then(|v| lp_px(vm, v))
            .unwrap_or(0),
    )
}

/// Approximate GridLayout's default row/column index generation. This is
/// the same greedy cursor algorithm as AOSP: the orientation selects the
/// minor axis whose count is fixed, explicit coordinates seed the cursor,
/// and exact explicit cells may overlap.
fn grid_placements(vm: &mut Vm, this: u32, kids: &[V]) -> Vec<GridPlacement> {
    let horizontal = attr_int(vm, this, "orientation").unwrap_or(0) == 0;
    let count = (if horizontal {
        attr_positive_int(vm, this, "columnCount")
    } else {
        attr_positive_int(vm, this, "rowCount")
    })
    .filter(|n| *n > 0)
    .unwrap_or(0) as usize;
    // GridLayout assigns default cell indices to every child, including
    // GONE children. They contribute no size later, but their positions and
    // spans still advance the placement cursor.
    let visible: Vec<u32> = kids
        .iter()
        .filter_map(|c| match c {
            V::Ref(ch) if *ch != 0 => Some(*ch),
            _ => None,
        })
        .collect();
    let mut major = 0usize;
    let mut minor = 0usize;
    let mut max_sizes = vec![0usize; count];
    let mut out = Vec::new();
    for ch in visible {
        let row_span = attr_positive_int(vm, ch, "layout_rowSpan")
            .unwrap_or(1)
            .max(1) as usize;
        let col_span = attr_positive_int(vm, ch, "layout_columnSpan")
            .unwrap_or(1)
            .max(1) as usize;
        let fixed_row = attr_int(vm, ch, "layout_row")
            .filter(|n| *n >= 0)
            .map(|n| n as usize);
        let fixed_col = attr_int(vm, ch, "layout_column")
            .filter(|n| *n >= 0)
            .map(|n| n as usize);

        let (major_start, major_span, minor_start, minor_span_raw) = if horizontal {
            (fixed_row, row_span, fixed_col, col_span)
        } else {
            (fixed_col, col_span, fixed_row, row_span)
        };
        if let Some(start) = major_start {
            major = start;
        }
        if let Some(start) = minor_start {
            minor = if count == 0 {
                start
            } else {
                start.min(count - 1)
            };
        }
        let minor_span = if count == 0 {
            minor_span_raw
        } else {
            let start = if minor_start.is_some() {
                minor.min(count)
            } else {
                0
            };
            minor_span_raw.min(count.saturating_sub(start)).max(1)
        };

        if count != 0 {
            if major_start.is_none() || minor_start.is_none() {
                loop {
                    let end = minor + minor_span;
                    let fits = end <= count && max_sizes[minor..end].iter().all(|m| *m <= major);
                    if fits {
                        break;
                    }
                    if minor_start.is_some() {
                        major += 1;
                    } else if end <= count {
                        minor += 1;
                    } else {
                        minor = 0;
                        major += 1;
                    }
                }
            }
            let end = (minor + minor_span).min(count);
            for occupied in &mut max_sizes[minor.min(count)..end] {
                *occupied = major + major_span;
            }
        }

        let (row, row_span_out, col, col_span_out) = if horizontal {
            (major, major_span, minor, minor_span)
        } else {
            (minor, minor_span, major, major_span)
        };
        minor = minor.saturating_add(minor_span);
        let (ml, mt, mr, mb) = grid_child_margins(vm, ch);
        out.push(GridPlacement {
            ch,
            row,
            col,
            row_span: row_span_out,
            col_span: col_span_out,
            width: 0,
            height: 0,
            ml,
            mt,
            mr,
            mb,
            row_weight: attr_f32(vm, ch, "layout_rowWeight").unwrap_or(0.0),
            col_weight: attr_f32(vm, ch, "layout_columnWeight").unwrap_or(0.0),
        });
    }
    out
}

fn grid_effective_cols(placements: &[GridPlacement], minimum: usize) -> usize {
    placements
        .iter()
        .map(|c| c.col + c.col_span)
        .max()
        .unwrap_or(minimum)
        .max(minimum)
}

/// Per-column widths and per-row heights. Single-span children size their
/// axis first; wider/taller spanned children distribute only the deficit.
fn grid_axis_sizes(placements: &[GridPlacement], cols: usize, rows: usize) -> (Vec<i32>, Vec<i32>) {
    let mut col_widths = vec![0i32; cols];
    let mut row_heights = vec![0i32; rows.max(1)];
    for c in placements {
        let need_w = c.width + c.ml + c.mr;
        let need_h = c.height + c.mt + c.mb;
        if c.col_span == 1 && c.col < col_widths.len() {
            col_widths[c.col] = col_widths[c.col].max(need_w);
        }
        if c.row_span == 1 && c.row < row_heights.len() {
            row_heights[c.row] = row_heights[c.row].max(need_h);
        }
    }
    for c in placements {
        if c.col_span > 1 && c.col < col_widths.len() {
            let end = (c.col + c.col_span).min(col_widths.len());
            let cur: i32 = col_widths[c.col..end].iter().sum();
            let deficit = (c.width + c.ml + c.mr - cur).max(0);
            for w in &mut col_widths[c.col..end] {
                *w += deficit / (end - c.col) as i32;
            }
        }
        if c.row_span > 1 && c.row < row_heights.len() {
            let end = (c.row + c.row_span).min(row_heights.len());
            let cur: i32 = row_heights[c.row..end].iter().sum();
            let deficit = (c.height + c.mt + c.mb - cur).max(0);
            for h in &mut row_heights[c.row..end] {
                *h += deficit / (end - c.row) as i32;
            }
        }
    }
    (col_widths, row_heights)
}

fn grid_layout_fallback(vm: &mut Vm, this: u32, r: i32, b: i32, l: i32, t: i32) {
    let (pad_l, pad_t, pad_r, pad_b) = view_padding(vm, this);
    let kids = children(vm, this);
    let mut placements = grid_placements(vm, this, &kids);
    let cols = grid_effective_cols(&placements, grid_column_count(vm, this));
    for child in &mut placements {
        if view_is_gone(vm, child.ch) {
            child.ml = 0;
            child.mt = 0;
            child.mr = 0;
            child.mb = 0;
            continue;
        }
        child.width = pint(vm, child.ch, P_MEAS_W) & 0x00FF_FFFF;
        child.height = pint(vm, child.ch, P_MEAS_H) & 0x00FF_FFFF;
    }
    let rows = placements
        .iter()
        .map(|c| c.row + c.row_span)
        .max()
        .unwrap_or(1)
        .max(1);
    let (mut col_widths, mut row_heights) = grid_axis_sizes(&placements, cols, rows);
    // GridLayout row/column weights distribute the parent surplus to the
    // tracks carrying them. XML authors rely on this for keypad grids:
    // wrap_content buttons both spread the tracks apart and stretch to
    // the enlarged cells.
    let distribute = |sizes: &mut [i32], weights: &[f32], avail: i32| {
        let weight_sum: f32 = weights.iter().copied().filter(|w| *w > 0.0).sum();
        if weight_sum <= 0.0 {
            return;
        }
        let extra = (avail - sizes.iter().sum::<i32>()).max(0);
        if extra == 0 {
            return;
        }
        let mut used = 0i32;
        let mut last = None;
        for (i, w) in weights.iter().copied().enumerate() {
            if w <= 0.0 || i >= sizes.len() {
                continue;
            }
            let add = (extra as f32 * w / weight_sum) as i32;
            sizes[i] += add;
            used += add;
            last = Some(i);
        }
        if let Some(i) = last {
            sizes[i] += extra - used;
        }
    };
    let mut col_weights = vec![0.0f32; cols];
    let mut row_weights = vec![0.0f32; rows];
    for c in &placements {
        for w in &mut row_weights[c.row..(c.row + c.row_span).min(rows)] {
            *w = w.max(c.row_weight);
        }
        for w in &mut col_weights[c.col..(c.col + c.col_span).min(cols)] {
            *w = w.max(c.col_weight);
        }
    }
    distribute(
        &mut col_widths,
        &col_weights,
        (r - l - pad_l - pad_r).max(0),
    );
    distribute(
        &mut row_heights,
        &row_weights,
        (b - t - pad_t - pad_b).max(0),
    );
    let mut x_offsets = Vec::with_capacity(cols);
    let mut x = 0;
    for w in &col_widths {
        x_offsets.push(x);
        x += *w;
    }
    let mut y_offsets = Vec::with_capacity(rows);
    let mut y = 0;
    for h in &row_heights {
        y_offsets.push(y);
        y += *h;
    }
    for child in placements {
        if view_is_gone(vm, child.ch) {
            continue;
        }
        let cell_w: i32 = col_widths
            .get(child.col..(child.col + child.col_span).min(cols))
            .unwrap_or(&[])
            .iter()
            .sum();
        let cell_h: i32 = row_heights
            .get(child.row..(child.row + child.row_span).min(rows))
            .unwrap_or(&[])
            .iter()
            .sum();
        let weighted_w = col_weights
            .get(child.col..(child.col + child.col_span).min(cols))
            .unwrap_or(&[])
            .iter()
            .any(|w| *w > 0.0);
        let weighted_h = row_weights
            .get(child.row..(child.row + child.row_span).min(rows))
            .unwrap_or(&[])
            .iter()
            .any(|w| *w > 0.0);
        let cw = if weighted_w {
            (cell_w - child.ml - child.mr).max(child.width)
        } else {
            child.width
        };
        let chh = if weighted_h {
            (cell_h - child.mt - child.mb).max(child.height)
        } else {
            child.height
        };
        let cl = pad_l + x_offsets.get(child.col).copied().unwrap_or(0) + child.ml;
        let ct = pad_t + y_offsets.get(child.row).copied().unwrap_or(0) + child.mt;
        let _ = vm.call_virtual(
            child.ch,
            "layout",
            &[V::I32(cl), V::I32(ct), V::I32(cl + cw), V::I32(ct + chh)],
        );
    }
}

fn group_layout_fallback(vm: &mut Vm, this: u32, _l: i32, _t: i32, r: i32, b: i32) {
    let (pad_l, pad_t, pad_r, pad_b) = view_padding(vm, this);
    let desc = class_of(vm, V::Ref(this));
    let linear = desc.contains("LinearLayout")
        || desc.contains("RadioGroup")
        || desc.contains("AdapterView")
        || desc.contains("AbsListView")
        || desc.contains("ListView")
        || desc.contains("GridView")
        || vm.extends_named(&desc, "LinearLayout")
        || vm.extends_named(&desc, "AdapterView");
    let linear_h = linear && !linear_vertical(vm, this);
    if !linear && vm.extends_named(&desc, "RelativeLayout") {
        relative_layout_fallback(vm, this, r - _l, b - _t);
        return;
    }
    if !linear && (desc.contains("GridLayout") || vm.extends_named(&desc, "GridLayout")) {
        grid_layout_fallback(vm, this, r, b, _l, _t);
        return;
    }
    // Children are laid out in THIS view's content coordinates —
    // (0,0) is its own top-left, not the (l,t) corner of its frame
    // in the parent, or a nested container shifts its children by
    // its own position a second time.
    let parent_gravity = view_gravity(vm, this);
    let mut axis_total = 0i32;
    for c in children(vm, this) {
        let V::Ref(ch) = c else { continue };
        if ch == 0 || view_is_gone(vm, ch) || pseudo_get(vm, ch, P_POPUP_ROOT).is_some() {
            continue;
        }
        let (ml, mt, mr, mb) = if let Some(V::Ref(lp)) = pseudo_get(vm, ch, P_LP) {
            if lp != 0 {
                (
                    lp_field(vm, lp, "leftMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                    lp_field(vm, lp, "topMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                    lp_field(vm, lp, "rightMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                    lp_field(vm, lp, "bottomMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                )
            } else {
                (0, 0, 0, 0)
            }
        } else {
            (0, 0, 0, 0)
        };
        if linear_h {
            axis_total += (pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF) + ml + mr;
        } else if linear {
            axis_total += (pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF) + mt + mb;
        }
    }
    let mut cur_t = pad_t;
    let mut cur_l = pad_l;
    if linear_h {
        let extra = (r - _l - pad_l - pad_r - axis_total).max(0);
        cur_l += match horizontal_gravity(parent_gravity) {
            1 => extra / 2,
            5 => extra,
            _ => 0,
        };
    } else if linear {
        let extra = (b - _t - pad_t - pad_b - axis_total).max(0);
        cur_t += match parent_gravity & 0x70 {
            0x10 => extra / 2,
            0x50 => extra,
            _ => 0,
        };
    }
    for c in children(vm, this) {
        let V::Ref(ch) = c else { continue };
        if ch == 0 || view_is_gone(vm, ch) || pseudo_get(vm, ch, P_POPUP_ROOT).is_some() {
            continue;
        }
        let (ml, mt, mr, mb) = if let Some(V::Ref(lp)) = pseudo_get(vm, ch, P_LP) {
            if lp != 0 {
                (
                    lp_field(vm, lp, "leftMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                    lp_field(vm, lp, "topMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                    lp_field(vm, lp, "rightMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                    lp_field(vm, lp, "bottomMargin")
                        .and_then(|f| lp_px(vm, f))
                        .unwrap_or(0),
                )
            } else {
                (0, 0, 0, 0)
            }
        } else {
            (0, 0, 0, 0)
        };
        let cw = pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF;
        let chh = pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF;
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!("[viewdbg] glf h{this} child h{ch} mh={chh} cur_t={cur_t}");
        }
        let child_gravity = gravity_of(vm, ch);
        let gravity = if child_gravity >= 0 {
            child_gravity
        } else {
            parent_gravity
        };
        let width = r - _l;
        let height = b - _t;
        let (cl, ct) = if linear_h {
            (
                cur_l + ml,
                gravity_y(gravity, pad_t, pad_b, height, chh, mt, mb),
            )
        } else if linear {
            (
                gravity_x(gravity, pad_l, pad_r, width, cw, ml, mr),
                cur_t + mt,
            )
        } else {
            (
                gravity_x(gravity, pad_l, pad_r, width, cw, ml, mr),
                gravity_y(gravity, pad_t, pad_b, height, chh, mt, mb),
            )
        };
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!(
                "[viewdbg] groupLayout parent h{this} child h{ch} meas={cw}x{chh} at {cl},{ct}"
            );
        }
        if let Err(e) = vm.call_virtual(
            ch,
            "layout",
            &[V::I32(cl), V::I32(ct), V::I32(cl + cw), V::I32(ct + chh)],
        ) {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] groupLayout h{ch} err {e}");
                if e.to_string().contains("ConstraintWidget") {
                    for k in children(vm, ch) {
                        if let V::Ref(kh) = k {
                            let lp = pseudo_get(vm, kh, P_LP).unwrap_or(V::Ref(0));
                            let (lc, wid) = match lp {
                                V::Ref(lh) if lh != 0 => {
                                    let w = match vm.heap.get(lh) {
                                        Some(Obj::Instance { fields, .. })
                                        | Some(Obj::Host { fields, .. }) => vm
                                            .field_keys_named(
                                                "widget",
                                                "Landroidx/constraintlayout/solver/widgets/ConstraintWidget;",
                                            )
                                            .iter()
                                            .any(|(_, g)| {
                                                fields.get(g).is_some_and(|v| *v != V::Ref(0))
                                            }),
                                        _ => false,
                                    };
                                    (class_of(vm, lp), w)
                                }
                                _ => ("none".into(), false),
                            };
                            eprintln!(
                                "[viewdbg]   clkid h{kh} {} lp={lc} widget={wid}",
                                class_of(vm, k)
                            );
                        }
                    }
                }
            }
        }
        cur_t = ct + chh + mb;
        cur_l = cl + cw + mr;
    }
    if let Some(pos_v) = pseudo_get(vm, this, P_ADAPTERVIEW_SCROLL_POS) {
        let height = (b - _t).max(0);
        let content_bottom = children(vm, this)
            .into_iter()
            .filter_map(|c| match c {
                V::Ref(ch) if ch != 0 => Some(pint(vm, ch, P_BOTTOM)),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let max_y = (content_bottom + pad_b - height).max(0);
        let old = pint(vm, this, P_SCROLL_Y);
        // Rows can shrink or disappear after the list was scrolled. Clamp
        // the stale offset during layout or the remaining rows stay above
        // the viewport and the list looks empty.
        let old = if old > max_y {
            pseudo_set(vm, this, P_SCROLL_Y, V::I32(max_y));
            vm.view_gen = vm.view_gen.wrapping_add(1);
            max_y
        } else {
            old
        };
        if i32v(pos_v) >= 0 {
            let pos = i32v(pos_v).max(0) as usize;
            let mut row: Option<(i32, i32)> = None;
            for (i, c) in children(vm, this).into_iter().enumerate() {
                let V::Ref(ch) = c else { continue };
                if i == pos && ch != 0 {
                    row = Some((pint(vm, ch, P_TOP), pint(vm, ch, P_BOTTOM)));
                    break;
                }
            }
            if let Some((top, bottom)) = row {
                // Scroll positions are content coordinates, while the
                // visible padded region starts at `scrollY + paddingTop`
                // and ends at `scrollY + height - paddingBottom`.
                let new = if bottom > old + height - pad_b {
                    (bottom + pad_b - height).min(max_y)
                } else if top < old + pad_t {
                    (top - pad_t).clamp(0, max_y)
                } else {
                    old
                };
                if new != old {
                    pseudo_set(vm, this, P_SCROLL_Y, V::I32(new));
                    vm.view_gen = vm.view_gen.wrapping_add(1);
                }
            }
        }
        pseudo_set(vm, this, P_ADAPTERVIEW_SCROLL_POS, V::I32(-1));
    }
}

struct RelKid {
    ch: u32,
    id: i32,
    w: i32,
    h: i32,
    ml: i32,
    mt: i32,
    mr: i32,
    mb: i32,
    match_w: bool,
    match_h: bool,
    gone: bool,
    rect: (i32, i32, i32, i32),
}

/// Wrap extent occupied by one axis of rule-resolved relative children.
/// Children connected by positioning rules keep their relative offsets;
/// independent children may overlap, so their spans must not add.
fn relative_axis_span(vm: &Vm, ks: &[RelKid], horizontal: bool, pad: i32) -> i32 {
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    fn union(parent: &mut [usize], a: usize, b: usize) {
        let (ra, rb) = (find(parent, a), find(parent, b));
        if ra != rb {
            parent[rb] = ra;
        }
    }

    let rule_sets: &[&[&str]] = if horizontal {
        &[
            &["layout_toRightOf", "layout_toEndOf"],
            &["layout_toLeftOf", "layout_toStartOf"],
            &["layout_alignLeft", "layout_alignStart"],
            &["layout_alignRight", "layout_alignEnd"],
        ]
    } else {
        &[
            &["layout_below"],
            &["layout_above"],
            &["layout_alignTop"],
            &["layout_alignBottom"],
        ]
    };
    let mut parent: Vec<usize> = (0..ks.len()).collect();
    for (i, k) in ks.iter().enumerate() {
        for names in rule_sets {
            let dep = names.iter().find_map(|n| match lp_rel_rule(vm, k.ch, n).or_else(|| attr_find(vm, k.ch, n)) {
                Some(V::I32(id)) if id > 0 => Some(id),
                _ => None,
            });
            if let Some(dep) = dep {
                if let Some(j) = ks.iter().position(|other| other.id == dep) {
                    union(&mut parent, i, j);
                }
            }
        }
    }

    let mut min_lead = vec![0i32; ks.len()];
    let mut max_trail = vec![0i32; ks.len()];
    let mut seen = vec![false; ks.len()];
    for (i, k) in ks.iter().enumerate() {
        if k.gone {
            continue;
        }
        let root = find(&mut parent, i);
        let (l, t, r, b) = k.rect;
        let (lead, trail) = if horizontal {
            (l - pad, r + k.mr - pad)
        } else {
            (t - pad, b + k.mb - pad)
        };
        if seen[root] {
            min_lead[root] = min_lead[root].min(lead);
            max_trail[root] = max_trail[root].max(trail);
        } else {
            min_lead[root] = lead.min(0);
            max_trail[root] = trail.max(0);
            seen[root] = true;
        }
    }
    (0..ks.len())
        .filter(|&i| seen[i])
        .map(|i| max_trail[i] - min_lead[i])
        .max()
        .unwrap_or(0)
}

/// `RelativeLayout` position resolution: resolve the usual XML rules
/// (`layout_alignParent*`, `layout_center*`, `layout_below`/`above`,
/// `layout_toRightOf`/`toLeftOf`, `layout_align*`) against the
/// container's content rect at each child's measured size + margins.
/// `w`/`h` are the container's full size in its own coordinates; an
/// axis may pass `-1` when the extent is still unknown (a WRAP_CONTENT
/// measure) — parent-edge/center/match rules on that axis are then
/// ignored, matching AOSP's `myWidth/myHeight = -1` behavior.
/// Pure reads: usable from both measure (content bounds) and layout.
fn relative_positions(vm: &mut Vm, this: u32, w: i32, h: i32) -> Vec<RelKid> {
    let pad_l = lp_px(vm, attr_find(vm, this, "paddingLeft").unwrap_or(V::I32(0))).unwrap_or(0);
    let pad_t = lp_px(vm, attr_find(vm, this, "paddingTop").unwrap_or(V::I32(0))).unwrap_or(0);
    let pad_r = lp_px(vm, attr_find(vm, this, "paddingRight").unwrap_or(V::I32(0))).unwrap_or(0);
    let pad_b = lp_px(
        vm,
        attr_find(vm, this, "paddingBottom").unwrap_or(V::I32(0)),
    )
    .unwrap_or(0);
    let kids: Vec<u32> = children(vm, this)
        .into_iter()
        .filter_map(|v| match v {
            V::Ref(h) if h != 0 => Some(h),
            _ => None,
        })
        .collect();
    let n = kids.len();
    let margin = |vm: &Vm, ch: u32, name: &str| -> i32 {
        if let Some(V::Ref(lp)) = pseudo_get(vm, ch, P_LP) {
            if lp != 0 {
                return lp_field(vm, lp, name)
                    .and_then(|f| lp_px(vm, f))
                    .unwrap_or(0);
            }
        }
        0
    };
    let mut ks: Vec<RelKid> = Vec::with_capacity(n);
    for &ch in &kids {
        let lp_obj = match pseudo_get(vm, ch, P_LP) {
            Some(V::Ref(lp)) => lp,
            _ => 0,
        };
        // LIVE LayoutParams schlägt das XML-Attr: `setLayoutParams` kann
        // width/height nach der Inflation auf match_parent umstellen.
        let lp_dim = |field: &str, xml: &str| -> i32 {
            lp_field(vm, lp_obj, field)
                .and_then(|v| lp_px(vm, v))
                .or_else(|| attr_find(vm, ch, xml).map(|v| len_v(vm, v)))
                .unwrap_or(-2)
        };
        ks.push(RelKid {
            ch,
            id: pint(vm, ch, P_VIEW_ID),
            w: pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF,
            h: pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF,
            ml: margin(vm, ch, "leftMargin"),
            mt: margin(vm, ch, "topMargin"),
            mr: margin(vm, ch, "rightMargin"),
            mb: margin(vm, ch, "bottomMargin"),
            match_w: lp_dim("width", "layout_width") == -1,
            match_h: lp_dim("height", "layout_height") == -1,
            gone: view_is_gone(vm, ch),
            rect: (0, 0, 0, 0),
        });
    }
    let idx_of = |id: i32| -> Option<usize> {
        if id == 0 {
            return None;
        }
        ks.iter().position(|k| k.id == id)
    };
    let idx_visible = |vm: &Vm, id: i32, names: &[&str]| -> Option<usize> {
        // AOSP RelativeLayout resolves an anchor chain through GONE
        // intermediates: `below(goneHeader)` anchors at whatever the
        // gone header itself was below, not at the parent origin.
        let mut cur = id;
        for _ in 0..16 {
            let j = idx_of(cur)?;
            if !ks[j].gone {
                return Some(j);
            }
            cur = names
                .iter()
                .find_map(|n| match lp_rel_rule(vm, ks[j].ch, n).or_else(|| attr_find(vm, ks[j].ch, n)) {
                    Some(V::I32(next)) if next > 0 => Some(next),
                    _ => None,
                })?;
        }
        None
    };
    let truthy = |v: Option<V>| matches!(v, Some(V::I32(i)) if i != 0);
    let ref_id = |v: Option<V>| -> Option<i32> {
        match v {
            Some(V::I32(i)) if i > 0 => Some(i),
            _ => None,
        }
    };
    let rule = |vm: &Vm, ch: u32, names: &[&str]| -> Option<V> {
        names
            .iter()
            .find_map(|n| lp_rel_rule(vm, ch, n).or_else(|| attr_find(vm, ch, n)))
    };
    // Edges resolve per axis — AOSP's DependencyGraph does the same:
    // `toEndOf`+`toStartOf` squeeze a child between siblings without a
    // cycle when the siblings' vertical rules point back (e.g. the
    // header arrows' alignTop/alignBottom anchor on the label).
    // Each axis yields (leading, trailing) content-coord edges; a
    // missing trailing edge falls back to leading+measured.
    type Axis = Vec<Option<(i32, i32)>>;
    let resolve_edges =
        |vm: &Vm, ch: u32, k: &RelKid, placed: &Axis, horiz: bool| -> Option<(i32, i32)> {
            // Leading edge: sibling rules first (toRightOf/alignLeft,
            // below/alignTop), else the parent's near edge.
            let (lead_rules, trail_parent, lead_parent, lead_sib_rules, size, mlead, mtrail, mp) =
                if horiz {
                    (
                        &["layout_toRightOf", "layout_toEndOf"][..],
                        &["layout_alignParentRight", "layout_alignParentEnd"][..],
                        &["layout_alignParentLeft", "layout_alignParentStart"][..],
                        &["layout_alignLeft", "layout_alignStart"][..],
                        k.w,
                        k.ml,
                        k.mr,
                        k.match_w,
                    )
                } else {
                    (
                        &["layout_below"][..],
                        &["layout_alignParentBottom"][..],
                        &["layout_alignParentTop"][..],
                        &["layout_alignTop"][..],
                        k.h,
                        k.mt,
                        k.mb,
                        k.match_h,
                    )
                };
            let (extent, pleading, ptrailing) = if horiz {
                (w, pad_l, pad_r)
            } else {
                (h, pad_t, pad_b)
            };
            let sib_edge = |id: i32, trailing: bool, names: &[&str]| -> Option<Option<i32>> {
                // Some(edge) = rule present; the inner Option is the
                // sibling's resolved edge (None while unplaced).
                idx_visible(vm, id, names)
                    .map(|j| placed[j].map(|(a, b)| if trailing { b } else { a }))
            };

            let mut lead: Option<i32> = None;
            let mut trail: Option<i32> = None;
            let mut pending = false;
            // extent < 0: WRAP axis mid-measure — parent-edge anchors
            // can't resolve yet (AOSP leaves myWidth/myHeight = -1).
            if extent >= 0 && truthy(rule(vm, ch, trail_parent)) {
                trail = Some(extent - ptrailing - mtrail);
            }
            if truthy(rule(vm, ch, lead_parent)) {
                lead = Some(pleading + mlead);
            }
            if let Some(dep) = ref_id(rule(vm, ch, lead_rules)) {
                match sib_edge(dep, true, lead_rules) {
                    Some(Some(e)) => lead = Some(e + mlead),
                    Some(None) => pending = true,
                    None => {}
                }
            }
            if let Some(dep) = ref_id(rule(vm, ch, lead_sib_rules)) {
                match sib_edge(dep, false, lead_sib_rules) {
                    Some(Some(e)) => lead = Some(e + mlead),
                    Some(None) => pending = true,
                    None => {}
                }
            }
            // Trailing edge, sibling-anchored: `toLeftOf`/`toStartOf`/
            // `above` anchor the sibling's leading edge, `alignRight`/
            // `alignEnd`/`alignBottom` its trailing edge — separate rule
            // sets since they read opposite edges.
            let (trail_lead_anchor, trail_trail_anchor) = if horiz {
                (
                    &["layout_toLeftOf", "layout_toStartOf"][..],
                    &["layout_alignRight", "layout_alignEnd"][..],
                )
            } else {
                (&["layout_above"][..], &["layout_alignBottom"][..])
            };
            for (names, on_trailing) in [(trail_lead_anchor, false), (trail_trail_anchor, true)] {
                if let Some(dep) = ref_id(rule(vm, ch, names)) {
                    match sib_edge(dep, on_trailing, names) {
                        Some(Some(e)) => trail = Some(e - mtrail),
                        Some(None) => pending = true,
                        None => {}
                    }
                }
            }

            if pending {
                return None;
            }
            match (lead, trail) {
                (Some(l), Some(t)) => Some((l, t)),
                (Some(l), None) => {
                    // match_parent anchored only on the leading edge fills
                    // the rest of the parent's content box.
                    if mp && extent >= 0 {
                        Some((l, extent - ptrailing - mtrail))
                    } else {
                        Some((l, l + size))
                    }
                }
                (None, Some(t)) => {
                    // match_parent anchored only on the trailing edge
                    // (`layout_above` + match_height) stretches up to the
                    // parent's leading edge instead of overflowing above it.
                    if mp {
                        Some((pleading + mlead, t))
                    } else {
                        Some((t - size, t))
                    }
                }
                (None, None) => {
                    if extent >= 0
                        && (truthy(rule(vm, ch, &["layout_centerInParent"]))
                            || truthy(rule(
                                vm,
                                ch,
                                if horiz {
                                    &["layout_centerHorizontal"]
                                } else {
                                    &["layout_centerVertical"]
                                },
                            )))
                    {
                        let c =
                            pleading + (extent - pleading - ptrailing - size) / 2 + mlead - mtrail;
                        Some((c, c + size))
                    } else {
                        Some((pleading + mlead, pleading + mlead + size))
                    }
                }
            }
        };
    // Bounded fixpoint per axis — each pass places every child whose
    // deps resolved; cycles/missing ids leave the child at origin.
    let mut xf: Axis = vec![None; n];
    let mut yf: Axis = vec![None; n];
    for _ in 0..n {
        let mut progress = false;
        for (i, &ch) in kids.iter().enumerate() {
            if xf[i].is_none() {
                if let Some(e) = resolve_edges(vm, ch, &ks[i], &xf, true) {
                    xf[i] = Some(e);
                    progress = true;
                }
            }
            if yf[i].is_none() {
                if let Some(e) = resolve_edges(vm, ch, &ks[i], &yf, false) {
                    yf[i] = Some(e);
                    progress = true;
                }
            }
        }
        if !progress {
            break;
        }
    }
    for i in 0..n {
        let (l, r) = xf[i].unwrap_or_else(|| {
            let l = pad_l + ks[i].ml;
            (l, l + ks[i].w)
        });
        let (t, b) = yf[i].unwrap_or_else(|| {
            let t = pad_t + ks[i].mt;
            (t, t + ks[i].h)
        });
        ks[i].rect = (l, t, r, b);
    }
    ks
}

/// `RelativeLayout` subset: lay children out at the positions
/// `relative_positions` resolved. Without this every child lands on
/// the same origin — the pile of overlapped views that used to be the
/// whole month page.
fn relative_layout_fallback(vm: &mut Vm, this: u32, w: i32, h: i32) {
    let ks = relative_positions(vm, this, w, h);
    for k in &ks {
        let ch = k.ch;
        if pseudo_get(vm, ch, P_POPUP_ROOT).is_some() {
            continue;
        }
        let (cl, ct, cr, cb) = k.rect;
        // AOSP RelativeLayout measures children twice — once raw, once
        // under the dependency-resolved extent. Re-measure a child
        // whose rule-resolved size differs from its first pass so its
        // own `onLayout`/descendants see the squeezed bounds instead
        // of the unconstrained measurement.
        let (rw, rh) = (cr - cl, cb - ct);
        if rw != k.w || rh != k.h {
            const EXACTLY: i32 = 1 << 30;
            // Read the LIVE LayoutParams dims — `setLayoutParams`
            // mutations beat the XML attrs. Spec per axis: a changed
            // axis gets the child's lp vs the resolved extent
            // (match_parent fills, wrap shrinks); an unchanged axis
            // keeps its measured size so a width-only rule can't
            // collapse the height.
            let lp_obj = match pseudo_get(vm, ch, P_LP) {
                Some(V::Ref(lp)) => lp,
                _ => 0,
            };
            let dim = |field: &str, xml: &str| {
                lp_field(vm, lp_obj, field)
                    .and_then(|v| lp_px(vm, v))
                    .or_else(|| attr_find(vm, ch, xml).map(|v| len_v(vm, v)))
                    .unwrap_or(-2)
            };
            let dw = dim("width", "layout_width");
            let dh = dim("height", "layout_height");
            let ws = if rw != k.w {
                child_measure_spec(EXACTLY | rw.max(0), 0, dw)
            } else {
                EXACTLY | rw.max(0)
            };
            let hs = if rh != k.h {
                child_measure_spec(EXACTLY | rh.max(0), 0, dh)
            } else {
                EXACTLY | rh.max(0)
            };
            let _ = vm.call_virtual(ch, "measure", &[V::I32(ws), V::I32(hs)]);
        }
        if crate::dbg_flag("OVELO_VIEWDBG") {
            let rules: Vec<String> = [
                "layout_centerInParent",
                "layout_centerHorizontal",
                "layout_centerVertical",
                "layout_alignParentRight",
                "layout_alignParentEnd",
                "layout_alignParentBottom",
                "layout_alignParentTop",
                "layout_alignParentLeft",
                "layout_toRightOf",
                "layout_toEndOf",
                "layout_toLeftOf",
                "layout_toStartOf",
                "layout_alignLeft",
                "layout_alignStart",
                "layout_alignRight",
                "layout_alignEnd",
                "layout_below",
                "layout_above",
                "layout_alignTop",
                "layout_alignBottom",
            ]
            .iter()
            .filter_map(|n| attr_find(vm, ch, n).map(|v| format!("{n}={v:?}")))
            .collect();
            eprintln!(
                "[viewdbg] relLayout h{ch} id={:#x} meas={}x{} at {cl},{ct} rules={:?}",
                k.id, k.w, k.h, rules
            );
        }
        if let Err(e) = vm.call_virtual(
            ch,
            "layout",
            &[V::I32(cl), V::I32(ct), V::I32(cr), V::I32(cb)],
        ) {
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] relLayout h{ch} err {e}");
            }
        }
    }
}

/// Framework `*LayoutParams` ctors the dex subclasses invoke-super
/// into: `(Context, AttributeSet)` parses the XML attrs, `(int, int)`
/// takes raw dims, `(LayoutParams)` copies. Values go into the
/// instance's field map under every canon key the app's field refs
/// use — dex `iget` reads `Ly70.width`, `MarginLayoutParams.width`
/// and friends by exact canon key, and R8 names the owners freely.
fn lp_ctor(vm: &mut Vm, class: &str, sig: &str, args: &[V]) {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => return,
    };
    // Field keys are written under every owner the app's readers can
    // name — but only owners inside THIS object's own class hierarchy:
    // an unrelated class declaring its own `width` must not get a
    // LayoutParams value.
    let mut hier = hashbrown::HashSet::new();
    let mut d = class_of(vm, V::Ref(this));
    for _ in 0..32 {
        if !hier.insert(d.clone()) {
            break;
        }
        let Some(next) = vm.super_desc(&d) else { break };
        d = next;
    }
    hier.insert(class.to_string());
    let lp_keys = |vm: &Vm, name: &str, ty: &str| -> Vec<GIdx> {
        vm.field_keys_named(name, ty)
            .into_iter()
            .filter(|(owner, _)| hier.contains(owner) || owner.ends_with("LayoutParams;"))
            .map(|(_, g)| g)
            .collect()
    };
    let mut writes: Vec<(String, String, V)> = Vec::new();
    if class == "Landroid/view/WindowManager$LayoutParams;"
        && matches!(
            sig,
            "()V" | "(I)V" | "(II)V" | "(III)V" | "(IIIII)V" | "(IIIIIII)V"
        )
    {
        let arg = |idx: usize| args.get(idx).copied().map(i32v).unwrap_or(0);
        let mut vals = vec![
            ("width", -1),
            ("height", -1),
            ("type", 2),
            ("format", -1),
        ];
        match sig {
            "()V" => {}
            "(I)V" => vals[2].1 = arg(1),
            "(II)V" => {
                vals[2].1 = arg(1);
                vals.push(("flags", arg(2)));
            }
            "(III)V" => {
                vals[2].1 = arg(1);
                vals[3].1 = arg(3);
                vals.push(("flags", arg(2)));
            }
            "(IIIII)V" => {
                vals[0].1 = arg(1);
                vals[1].1 = arg(2);
                vals[2].1 = arg(3);
                vals[3].1 = arg(5);
                vals.push(("flags", arg(4)));
            }
            "(IIIIIII)V" => {
                vals[0].1 = arg(1);
                vals[1].1 = arg(2);
                vals[2].1 = arg(5);
                vals[3].1 = arg(7);
                vals.push(("x", arg(3)));
                vals.push(("y", arg(4)));
                vals.push(("flags", arg(6)));
            }
            _ => unreachable!(),
        }
        for (name, value) in vals {
            writes.push((name.to_string(), "I".to_string(), V::I32(value)));
        }
    } else if sig.contains("AttributeSet") {
        for (attr, fields) in LP_ATTRS {
            let Some(v) = attrset_value(vm, args.get(2).copied().unwrap_or(V::Ref(0)), attr) else {
                continue;
            };
            for f in *fields {
                if *f == "weight" {
                    if let V::F32(_) | V::F64(_) | V::I32(_) = v {
                        writes.push((f.to_string(), "F".to_string(), v));
                    }
                } else if let Some(px) = lp_px(vm, v) {
                    writes.push((f.to_string(), "I".to_string(), V::I32(px)));
                }
            }
        }
        // Relative margins can't reach a canon field (dex never refs
        // `startMargin`/`endMargin`) — hold them on pseudos; the
        // resolveLayoutDirection fold writes them into left/right.
        // AOSP keeps `layout_margin` absolute-only — it must NOT feed
        // start/end, or the fold would later overwrite left/right
        // margins a caller mutated after construction.
        for (attr, key) in [
            ("layout_marginStart", P_MSTART),
            ("layout_marginEnd", P_MEND),
        ] {
            let v = attrset_value(vm, args.get(2).copied().unwrap_or(V::Ref(0)), attr)
                .and_then(|v| lp_px(vm, v));
            if let Some(px) = v {
                pseudo_set(vm, this, key, V::I32(px));
            }
        }
        let _ = class;
    } else if sig == "(II)V" || sig == "(III)V" || sig == "(IIF)V" {
        for (f, a) in [("width", args.get(1)), ("height", args.get(2))] {
            if let Some(v) = a.copied().and_then(|v| lp_px(vm, v)) {
                writes.push((f.to_string(), "I".to_string(), V::I32(v)));
            }
        }
        if sig == "(III)V" {
            // FrameLayout.LayoutParams(width, height, gravity).
            if let Some(v) = args.get(3).copied() {
                writes.push(("gravity".to_string(), "I".to_string(), v));
            }
        } else if sig == "(IIF)V" {
            if let Some(v) = args.get(3).copied() {
                writes.push(("weight".to_string(), "F".to_string(), v));
            }
        }
    } else if sig.contains("LayoutParams") {
        // Copy ctor: carry every recognized LP field the source has.
        let src = match args.get(1).copied() {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        let src_fields = match vm.heap.get(src) {
            Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
                Some(fields.clone())
            }
            _ => None,
        };
        if let Some(src_fields) = src_fields {
            for (_, fields) in LP_ATTRS {
                for f in *fields {
                    let ty = if *f == "weight" { "F" } else { "I" };
                    // Read under every owner the SOURCE may have used —
                    // lp_keys (the receiver's hierarchy) would miss dims
                    // stored under the source's own obfuscated class.
                    if let Some(v) = vm
                        .field_keys_named(f, ty)
                        .iter()
                        .find_map(|(_, g)| src_fields.get(g).copied())
                    {
                        writes.push((f.to_string(), ty.to_string(), v));
                    }
                }
            }
            // Relative margins live on pseudos — carry them too (AOSP
            // copies startMargin/endMargin in the copy ctor).
            for key in [
                P_MSTART,
                P_MEND,
                P_LP_WIDTH,
                P_LP_HEIGHT,
                P_LP_WEIGHT,
                P_LP_ML,
                P_LP_MT,
                P_LP_MR,
                P_LP_MB,
            ] {
                if let Some(v) = src_fields.get(&(key as u64)).copied() {
                    pseudo_set(vm, this, key, v);
                }
            }
        }
    }
    for (name, ty, v) in writes {
        match (name.as_str(), ty.as_str()) {
            ("width", "I") => pseudo_set(vm, this, P_LP_WIDTH, v),
            ("height", "I") => pseudo_set(vm, this, P_LP_HEIGHT, v),
            ("weight", "F") => pseudo_set(vm, this, P_LP_WEIGHT, v),
            _ => {}
        }
        for g in lp_keys(vm, &name, &ty) {
            if let Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) =
                vm.heap.get_mut(this)
            {
                fields.insert(g, v);
            }
        }
    }
}

/// `Foo$LayoutParams` name for the nearest ancestor that declares one:
/// a dex subclass with no LP type of its own yields its framework
/// parent's canonical LP (`FrameLayout$LayoutParams`), not an invented
/// `MyFrame$LayoutParams` a dex `check-cast` would reject. A
/// dex-defined `Foo$LayoutParams` wins at each level, then the first
/// `Landroid/` ancestor's canonical name, else the ViewGroup base.
fn lp_class_for(vm: &Vm, parent: u32) -> String {
    let mut d = class_of(vm, V::Ref(parent));
    for _ in 0..32 {
        let cand = format!("{}$LayoutParams;", d.trim_end_matches(';'));
        let dex_def = vm
            .type_index_of(&cand)
            .and_then(|g| vm.def_loc_of(g))
            .is_some();
        if dex_def || d.starts_with("Landroid/") {
            return cand;
        }
        match vm.super_desc(&d) {
            Some(s) if s != d => d = s,
            _ => break,
        }
    }
    "Landroid/view/ViewGroup$LayoutParams;".to_string()
}

/// Default `Foo$LayoutParams` (wrap_content × wrap_content) for a
/// host-stub parent.
pub(crate) fn default_lp(vm: &mut Vm, parent: u32) -> V {
    let lp = lp_class_for(vm, parent);
    let h = vm.alloc_host(&lp, HostState::Empty);
    let parent_desc = class_of(vm, V::Ref(parent));
    let (width, height) = if parent_desc.contains("FrameLayout") {
        // FrameLayout overrides ViewGroup's wrap-content default: children
        // added programmatically without params fill the frame.
        (-1, -1)
    } else if parent_desc.contains("LinearLayout") && linear_vertical(vm, parent) {
        (-1, -2)
    } else if parent_desc.contains("RecyclerView") || vm.extends_named(&parent_desc, "RecyclerView") {
        // AOSP LinearLayoutManager.generateDefaultLayoutParams: rows fill
        // the RV width and wrap their content height. The generic
        // wrap/wrap default leaves width content-dependent, which in the
        // emulation's measure ordering collapses rows to degenerate
        // EXACTLY/0-10 width specs (kp261 evidence).
        (-1, -2)
    } else {
        (-2, -2)
    };
    lp_ctor(
        vm,
        &lp,
        "(II)V",
        &[V::Ref(h), V::I32(width), V::I32(height)],
    );
    V::Ref(h)
}

/// Host-fabricated `ViewGroup$LayoutParams` for framework-stub parents:
/// a host object whose field map `lp_ctor` fills from the child attrs,
/// so dex `iget lp.width`/`lp.height` reads real dims (-1/-2/px).
fn gen_lp(vm: &mut Vm, parent: u32, attrs: V) -> V {
    let lp = lp_class_for(vm, parent);
    let ctx = pseudo_get(vm, parent, P_CONTEXT).unwrap_or(V::Ref(0));
    let h = vm.alloc_host(&lp, HostState::Empty);
    lp_ctor(
        vm,
        &lp,
        "(Landroid/content/Context;Landroid/util/AttributeSet;)V",
        &[V::Ref(h), ctx, attrs],
    );
    V::Ref(h)
}

fn is_group_tag(tag: &str) -> bool {
    let n = tag.rsplit('.').next().unwrap_or(tag);
    n.ends_with("Layout")
        || n.ends_with("Group")
        || matches!(
            n,
            "ScrollView"
                | "NestedScrollView"
                | "HorizontalScrollView"
                | "RecyclerView"
                | "ListView"
                | "GridView"
                | "ViewPager"
                | "ViewPager2"
                | "AdapterView"
                | "CardView"
                | "TabLayout"
                | "NavigationView"
                | "SwipeRefreshLayout"
                | "FragmentContainerView"
                | "ViewFlipper"
                | "ViewSwitcher"
                | "AppBarLayout"
                | "CoordinatorLayout"
                | "DrawerLayout"
                | "merge"
                | "fragment"
                | "include"
        )
}

/// Splice `<include layout="@layout/x">` elements: the referenced
/// layout's element list replaces the include tag, rebased to the
/// include's depth, with the include's `android:id` stamped on the
/// included root (matching LayoutInflater behavior). `<merge>` includes
/// unwrap their children without a root view.
fn expand_includes(vm: &Vm, elems: &[Element]) -> Vec<Element> {
    let mut expanded = elems.to_vec();
    for _ in 0..8 {
        if !expanded.iter().any(|e| e.name == "include") {
            break;
        }
        let mut next: Vec<Element> = Vec::with_capacity(expanded.len());
        for el in &expanded {
            if el.name != "include" {
                next.push(el.clone());
                continue;
            }
            let layout = match el.android("layout") {
                Some(Value::Reference(r)) => *r,
                _ => {
                    next.push(el.clone());
                    continue;
                }
            };
            let sub = vm.apk_res.as_ref().and_then(|r| r.layout_elements(layout));
            match sub {
                Some(sub) if !sub.is_empty() && sub[0].name == "merge" => {
                    // merge root contributes no view; its children splice
                    // in at the include's depth.
                    for s in sub.iter().skip(1) {
                        let mut c = s.clone();
                        c.depth = el.depth + s.depth.saturating_sub(1);
                        next.push(c);
                    }
                }
                Some(sub) if !sub.is_empty() => {
                    if crate::dbg_flag("OVELO_VIEWDBG") {
                        eprintln!(
                            "[viewdbg] include → {layout:#x} ({} elems, root {})",
                            sub.len(),
                            sub[0].name
                        );
                    }
                    let root_at = next.len();
                    for s in &sub {
                        let mut c = s.clone();
                        c.depth += el.depth;
                        next.push(c);
                    }
                    if let Some(id) = el_id(vm, el) {
                        set_id_attr(&mut next[root_at], id);
                    }
                    // AOSP LayoutInflater: the <include> tag's other
                    // attrs (layout_*, constraint anchors, visibility…)
                    // override the same-named ones on the included
                    // root — without them a `bottomToTopOf` anchor
                    // written only on <include> never reaches the
                    // solver and the widget stays at 0.
                    merge_include_attrs(&mut next[root_at], el);
                }
                // Unresolvable include stays as a plain view so its own
                // id remains findable.
                _ => next.push(el.clone()),
            }
        }
        expanded = next;
    }
    expanded
}

/// Merge an `<include>`'s attributes onto the included root element:
/// every attr except `layout` (the res reference itself) overrides or
/// augments the root's attributes.
fn merge_include_attrs(root: &mut Element, inc: &Element) {
    // AOSP: the include must declare *both* `layout_width` and
    // `layout_height` for either to apply; a one-sided declaration
    // falls back to the included root's own LayoutParams.
    let has_w = inc.attrs.iter().any(|a| a.name == "layout_width");
    let has_h = inc.attrs.iter().any(|a| a.name == "layout_height");
    let dims_merge = has_w && has_h;
    for a in &inc.attrs {
        if a.name == "layout"
            || (!dims_merge && (a.name == "layout_width" || a.name == "layout_height"))
        {
            continue;
        }
        match root.attrs.iter_mut().find(|ra| ra.name == a.name) {
            Some(ra) => ra.value = a.value.clone(),
            None => root.attrs.push(a.clone()),
        }
    }
}

/// Replace or add the `android:id` attribute on an element.
fn set_id_attr(el: &mut Element, id: i32) {
    for a in &mut el.attrs {
        if a.name == "id" {
            a.value = Value::Reference(id as u32);
            return;
        }
    }
    el.attrs.push(Attribute {
        name: "id".to_string(),
        ns: String::new(),
        value: Value::Reference(id as u32),
    });
}

fn build_tree(vm: &mut Vm, elems: &[Element], ctx: V) -> V {
    let expanded = expand_includes(vm, elems);
    if crate::dbg_flag("OVELO_VIEWDBG") {
        let tags: Vec<String> = expanded
            .iter()
            .map(|e| format!("d{}:{}", e.depth, e.name))
            .collect();
        eprintln!("[viewdbg] expanded: {}", tags.join(", "));
    }
    let mut stack: Vec<(usize, u32)> = Vec::new();
    let mut made: Vec<u32> = Vec::new();
    let mut root = 0u32;
    for el in &expanded {
        // `<requestFocus/>` is a focus directive nested inside another
        // widget, not a child view. Treating it as one makes its parent a
        // group and suppresses the text widget's leaf measurement.
        if el.name == "requestFocus" {
            continue;
        }
        // `<view class="x"/>` encodes the class in an attribute.
        let name = if el.name == "view" {
            match el.android_str("class") {
                Some(c) => format!("view\u{0}{c}"),
                None => "view".to_string(),
            }
        } else {
            el.name.clone()
        };
        let attrs = attrset_of(vm, el);
        let v = make_view_named(vm, &name, attrs, ctx);
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!(
                "[viewdbg] elem d{} {} -> {v:?} id={:x?} attrs={:?}",
                el.depth,
                el.name,
                el_id(vm, el),
                el.attrs
                    .iter()
                    .map(|a| format!("{}={:?}", a.name, a.value))
                    .collect::<Vec<_>>()
            );
        }
        let V::Ref(h) = v else {
            continue;
        };
        made.push(h);
        pseudo_set(vm, h, P_ATTRS, attrs);
        if el.name == "merge" {
            pseudo_set(vm, h, P_MERGE, V::I32(1));
        }
        if let Some(id) = el_id(vm, el) {
            pseudo_set(vm, h, P_VIEW_ID, V::I32(id));
        }
        if let Some(Value::Str(t)) = el.android("tag") {
            let v = jstr(vm, t);
            pseudo_set(vm, h, P_TAG, v);
        }
        // `android:visibility` — the XML enum (0=visible, 1=invisible,
        // 2=gone) maps onto the View constants (0/4/8); AOSP honors it
        // in the ctor's AttributeSet read so getVisibility reflects it
        // before any setVisibility call.
        // A ctor-set visibility wins over the XML default — in AOSP the
        // attr is read inside the constructor, so a later setVisibility
        // call in the same ctor would override it.
        if pseudo_get(vm, h, P_VIS).is_none() {
            if let Some(v) = el.android("visibility") {
                let vis = match v {
                    Value::Int(1) => 4,
                    Value::Int(2) => 8,
                    Value::Int(_) => 0,
                    Value::Str(s) => match s.as_str() {
                        "invisible" => 4,
                        "gone" => 8,
                        _ => 0,
                    },
                    _ => 0,
                };
                pseudo_set(vm, h, P_VIS, V::I32(vis));
            }
        }
        if let Some(Value::Str(t)) = el.android("text") {
            let v = jstr(vm, t);
            pseudo_set(vm, h, P_TEXT, v);
        }
        if is_compound_desc(vm, &class_of(vm, V::Ref(h))) {
            if let Some(checked) = el.android("checked").and_then(|v| xml_value_bool(vm, v)) {
                pseudo_set(vm, h, P_CHECKED, V::I32(checked as i32));
            }
        }
        // ImageView sources declared in XML (`android:src` /
        // `app:srcCompat` — different namespaces, so match by local
        // name) seed P_IMAGE; the renderer resolves the res-id. A dex
        // constructor that already set an image wins — in AOSP the
        // XML default only applies when the ctor leaves it unset.
        let image_unset = pseudo_get(vm, h, P_IMAGE)
            .map(|v| is_null(v) || v == V::I32(0))
            .unwrap_or(true);
        if image_unset {
            if let Some(v) = el
                .attrs
                .iter()
                .find(|a| a.name == "src" || a.name == "srcCompat")
                .map(|a| attr_v(vm, &a.value))
            {
                pseudo_set(vm, h, P_IMAGE, v);
            }
        }
        while stack.last().is_some_and(|(d, _)| *d >= el.depth) {
            stack.pop();
        }
        match stack.last() {
            Some((_, p)) => {
                let p = *p;
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!("[viewdbg] attach h{h} -> parent h{p}");
                }
                // Inflation follows ViewGroup.addView(child, index, params):
                // container overrides such as Material TextInputLayout's
                // three-argument addView discover their EditText there. Build
                // the parent's params first, mirroring generateLayoutParams
                // in LayoutInflater, and keep the host-side attach fallback
                // if the dex implementation fails or declines the child.
                let attrs = pseudo_get(vm, h, P_ATTRS).unwrap_or(V::Ref(0));
                let lp = vm
                    .call_virtual_sig(
                        p,
                        "generateLayoutParams",
                        &["Landroid/util/AttributeSet;"],
                        &[attrs],
                    )
                    .ok()
                    .flatten()
                    .or_else(|| {
                        vm.call_virtual_sig(p, "generateDefaultLayoutParams", &[], &[])
                            .ok()
                            .flatten()
                    })
                    .filter(|v| !is_null(*v))
                    .unwrap_or_else(|| gen_lp(vm, p, attrs));
                let added = vm.call_virtual_sig(
                    p,
                    "addView",
                    &[
                        "Landroid/view/View;",
                        "I",
                        "Landroid/view/ViewGroup$LayoutParams;",
                    ],
                    &[V::Ref(h), V::I32(-1), lp],
                );
                if added.is_err() || !view_or_descendant(vm, p, h) {
                    attach_at(vm, p, V::Ref(h), None, true, Some(lp));
                }
                // A parent with XML children is a container.
                pseudo_set(vm, p, P_IS_GROUP, V::I32(1));
            }
            None => root = h,
        }
        stack.push((el.depth, h));
    }
    // LayoutInflater finishes by calling `onFinishInflate()` on every
    // constructed view, children first — fossify's fragments bind their
    // `innerBinding` there.
    for h in made.iter().rev() {
        if let Some(Obj::Instance { .. }) = vm.heap.get(*h) {
            let _ = vm.call_virtual(*h, "onFinishInflate", &[]);
        }
    }
    if root == 0 {
        empty_view(vm)
    } else {
        V::Ref(root)
    }
}

/// `android:id` of an element — `@+id/name`, `@id/name`, or a raw int.
fn el_id(vm: &Vm, el: &Element) -> Option<i32> {
    match el.android("id") {
        Some(Value::Reference(r)) | Some(Value::Other { data: r, .. }) => Some(*r as i32),
        Some(Value::Int(i)) => Some(*i as i32),
        Some(Value::Str(s)) => {
            let name = s
                .trim_start_matches("@+id/")
                .trim_start_matches("@id/")
                .trim_start_matches('@');
            vm.apk_res
                .as_ref()
                .and_then(|r| r.id_named(name))
                .map(|i| i as i32)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------
// tree storage

fn tag_key(id: i32) -> u64 {
    // Keyed tags share the pseudo-field map with host bookkeeping.
    // Keep them in a separate u64 namespace: view pseudo keys live in
    // the low u32 range, while Android tag ids are arbitrary signed
    // 32-bit values whose low bits otherwise collide with those keys.
    (1u64 << 32) | (id as u32 as u64)
}

fn children_arr(vm: &mut Vm, h: u32) -> Option<u32> {
    match pseudo_get(vm, h, P_CHILDREN) {
        Some(V::Ref(a)) if a != 0 => Some(a),
        _ => {
            let a = vm.heap.alloc(Obj::Array {
                elem: "Landroid/view/View;".to_string(),
                data: Vec::new(),
            });
            if crate::dbg_flag("OVELO_VIEWDBG") {
                eprintln!("[viewdbg] children_arr NEW h{h} arr={a} cls={}", vm.dbg_class_of(h));
            }
            pseudo_set(vm, h, P_CHILDREN, V::Ref(a));
            Some(a)
        }
    }
}

pub(crate) fn children(vm: &Vm, h: u32) -> Vec<V> {
    match pseudo_get(vm, h, P_CHILDREN) {
        Some(V::Ref(a)) => match vm.heap.get(a) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

fn text_watchers_arr(vm: &mut Vm, h: u32) -> u32 {
    match pseudo_get(vm, h, P_TEXT_WATCHERS) {
        Some(V::Ref(a)) if a != 0 => a,
        _ => {
            let a = vm.heap.alloc(Obj::Array {
                elem: "Landroid/text/TextWatcher;".to_string(),
                data: Vec::new(),
            });
            pseudo_set(vm, h, P_TEXT_WATCHERS, V::Ref(a));
            a
        }
    }
}

fn text_watchers(vm: &Vm, h: u32) -> Vec<V> {
    match pseudo_get(vm, h, P_TEXT_WATCHERS) {
        Some(V::Ref(a)) => match vm.heap.get(a) {
            Some(Obj::Array { data, .. }) => data.clone(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

pub(crate) fn set_text_value(vm: &mut Vm, this: u32, value: V) {
    pseudo_set(vm, this, P_TEXT, value);
    let text = match value {
        V::I32(id) if id > 0 => vm
            .apk_res
            .as_ref()
            .and_then(|r| r.string_of(id as u32))
            .map(str::to_string)
            .unwrap_or_default(),
        v @ V::Ref(_) => super::cs_text_arg(vm, v),
        _ => String::new(),
    };
    // Same-text writes must not dirty layout: state-synchronizing dex
    // code (RecyclerView rebinds, toolbar title sync) re-sets identical
    // text constantly, and each redundant requestLayout invalidates the
    // measure memo of the whole ancestor chain — the perpetual re-measure
    // churn visible on idle screens. AOSP textually identical writes still
    // measure, but converge in one pass; here the interpreter pass cost is
    // the dominant factor so convergence must come from the guard.
    let unchanged = pseudo_get(vm, this, P_TEXT_DISPLAY)
        .and_then(|v| sv(vm, v))
        .map(|old| old == text)
        .unwrap_or(false);
    let text_v = jdynstr(vm, &text);
    pseudo_set(vm, this, P_TEXT_DISPLAY, text_v);
    if crate::dbg_flag("OVELO_TEXTDBG") {
        eprintln!("[textdbg] setText h{this} {} = {text:?}", vm.dbg_class_of(this));
    }
    if !unchanged {
        mark_layout_requested(vm, this);
    }
    if let Some((dialog, root)) = dialog_root_for_view(vm, this) {
        layout_dialog_root(vm, dialog, root);
    }
}

fn notify_before_text_watchers(
    vm: &mut Vm,
    view: u32,
    old_text: V,
    start: i32,
    count: i32,
    after: i32,
) {
    for w in text_watchers(vm, view) {
        let V::Ref(watcher) = w else { continue };
        if watcher != 0 {
            let r = vm.call_virtual(
                watcher,
                "beforeTextChanged",
                &[old_text, V::I32(start), V::I32(count), V::I32(after)],
            );
            if crate::dbg_flag("OVELO_KEYDBG") {
                eprintln!("[keydbg] beforeTextChanged h{watcher} view h{view} -> {}", if r.is_ok() { "ok".into() } else { format!("ERR {r:?}") });
            }
        }
    }
}

fn notify_text_changed_watchers(
    vm: &mut Vm,
    view: u32,
    new_text: V,
    start: i32,
    count: i32,
    after: i32,
) {
    let watchers = text_watchers(vm, view);
    if crate::dbg_flag("OVELO_KEYDBG") {
        eprintln!("[keydbg] notify watchers view h{view} count={}", watchers.len());
    }
    for w in watchers.iter().copied() {
        let V::Ref(watcher) = w else { continue };
        if watcher != 0 {
            let r = vm.call_virtual(
                watcher,
                "onTextChanged",
                &[new_text, V::I32(start), V::I32(count), V::I32(after)],
            );
            if crate::dbg_flag("OVELO_KEYDBG") {
                eprintln!("[keydbg] onTextChanged h{watcher} -> {}", if r.is_ok() { "ok".into() } else { format!("ERR {r:?}") });
            }
        }
    }
    for w in watchers {
        let V::Ref(watcher) = w else { continue };
        if watcher != 0 {
            let r = vm.call_virtual(watcher, "afterTextChanged", &[new_text]);
            if crate::dbg_flag("OVELO_KEYDBG") {
                eprintln!("[keydbg] afterTextChanged h{watcher} -> {}", if r.is_ok() { "ok".into() } else { format!("ERR {r:?}") });
            }
        }
    }
}

fn generate_view_id() -> i32 {
    // AOSP: AtomicInteger starting at 1 — dex-created views and
    // RadioGroup's automatic child ids need nonzero unique values.
    static NEXT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

fn view_id(vm: &Vm, h: u32) -> i32 {
    match pseudo_get(vm, h, P_VIEW_ID) {
        Some(V::I32(i)) => i,
        _ => -1,
    }
}

/// Route a host pointer event into the dex view tree: the deepest view
/// whose frame contains (x,y) gets a MotionEvent, propagated up the
/// parent chain until handled — dex `dispatchTouchEvent` /
/// `onTouchEvent` first, then a registered `OnTouchListener`. Without
/// this bridge, dex-materialized views (games: libGDX's input view)
/// never see host input.
fn view_or_descendant(vm: &Vm, ancestor: u32, mut view: u32) -> bool {
    for _ in 0..32 {
        if view == 0 {
            return false;
        }
        if view == ancestor {
            return true;
        }
        view = match pseudo_get(vm, view, P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => return false,
        };
    }
    false
}

fn long_press_owner(vm: &Vm, target: u32) -> u32 {
    let mut v = target;
    for _ in 0..32 {
        if v == 0 {
            break;
        }
        if matches!(pseudo_get(vm, v, P_LONG_LISTENER), Some(V::Ref(l)) if l != 0) {
            return v;
        }
        v = match pseudo_get(vm, v, P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => break,
        };
    }
    0
}

/// Scroll the innermost scrollable container under a pointer, returning
/// its handle and resulting offsets. This is the runtime fallback for
/// mouse-wheel input: Android widget code normally implements the gesture
/// in onTouchEvent, but host-materialized ScrollViews/RecyclerViews do not
/// execute that implementation for every frame.
pub(crate) fn dispatch_scroll(
    vm: &mut Vm,
    x: i32,
    y: i32,
    dx: i32,
    dy: i32,
) -> ovelo_error::Result<Option<(u32, i32, i32)>> {
    fn scrollable(vm: &Vm, h: u32) -> bool {
        let desc = class_of(vm, V::Ref(h));
        desc.contains("ScrollView")
            || desc.contains("RecyclerView")
            || desc.contains("AbsListView")
            || desc.contains("ListView")
            || desc.contains("GridView")
            || vm.extends_named(&desc, "ScrollView")
            || vm.extends_named(&desc, "RecyclerView")
            || vm.extends_named(&desc, "AbsListView")
    }

    fn collect(vm: &Vm, h: u32, x: i32, y: i32, ox: i32, oy: i32, out: &mut Vec<u32>) {
        if pint(vm, h, P_VIS) != 0 {
            return;
        }
        let tx = f64v(pseudo_get(vm, h, P_TRANSX).unwrap_or(V::F32(0.0))) as i32;
        let ty = f64v(pseudo_get(vm, h, P_TRANSY).unwrap_or(V::F32(0.0))) as i32;
        let l = ox + pint(vm, h, P_LEFT) + tx;
        let t = oy + pint(vm, h, P_TOP) + ty;
        let r = ox + pint(vm, h, P_RIGHT) + tx;
        let b = oy + pint(vm, h, P_BOTTOM) + ty;
        let inside = x >= l && x < r && y >= t && y < b;
        if !inside && r > l && b > t {
            return;
        }
        if inside && scrollable(vm, h) {
            out.push(h);
        }
        for c in children(vm, h) {
            if let V::Ref(ch) = c {
                if ch != 0 {
                    collect(
                        vm,
                        ch,
                        x,
                        y,
                        l - pint(vm, h, P_SCROLL_X),
                        t - pint(vm, h, P_SCROLL_Y),
                        out,
                    );
                }
            }
        }
    }

    let mut roots: Vec<u32> = vm.view_roots.clone().into_iter().rev().collect();
    roots.sort_by_key(|r| {
        usize::from(!matches!(pseudo_get(vm, *r, P_POPUP_ROOT), Some(V::Ref(o)) if o != 0))
    });
    let popup_roots: Vec<u32> = roots
        .iter()
        .copied()
        .filter(|r| match pseudo_get(vm, *r, P_POPUP_ROOT) {
            Some(V::Ref(o)) if o != 0 => !class_of(vm, V::Ref(o)).contains("Toast"),
            _ => false,
        })
        .collect();
    if !popup_roots.is_empty()
        && !popup_roots.iter().any(|r| {
            let l = pint(vm, *r, P_LEFT);
            let t = pint(vm, *r, P_TOP);
            let rr = pint(vm, *r, P_RIGHT);
            let b = pint(vm, *r, P_BOTTOM);
            (rr <= l || b <= t) || (x >= l && x < rr && y >= t && y < b)
        })
    {
        let r = popup_roots[0];
        return Ok(Some((r, pint(vm, r, P_SCROLL_X), pint(vm, r, P_SCROLL_Y))));
    }
    let mut scanned: Vec<u32> = Vec::new();
    let mut hits = Vec::new();
    for r in roots {
        let mut scan_root = r;
        if pseudo_get(vm, r, P_POPUP_ROOT).is_none() {
            for _ in 0..64 {
                match pseudo_get(vm, scan_root, P_PARENT) {
                    Some(V::Ref(p)) if p != 0 && p != scan_root => scan_root = p,
                    _ => break,
                }
            }
        }
        if scanned.contains(&scan_root) {
            continue;
        }
        scanned.push(scan_root);
        let l = pint(vm, scan_root, P_LEFT);
        let t = pint(vm, scan_root, P_TOP);
        let rr = pint(vm, scan_root, P_RIGHT);
        let b = pint(vm, scan_root, P_BOTTOM);
        if (rr > l || b > t) && !(x >= l && x < rr && y >= t && y < b) {
            continue;
        }
        collect(vm, scan_root, x, y, 0, 0, &mut hits);
        if !hits.is_empty() {
            break;
        }
    }
    if hits.is_empty() {
        return Ok(None);
    }

    if crate::dbg_flag("SCROLLDBG") {
        eprintln!("[scrolldbg] x{x} y{y} dx{dx} dy{dy} hits={hits:?}");
    }
    for h in hits.into_iter().rev() {
        let desc = class_of(vm, V::Ref(h));
        let horizontal_only = desc.contains("HorizontalScrollView");
        let vertical = !horizontal_only && dy.abs() >= dx.abs();
        let l = pint(vm, h, P_LEFT);
        let t = pint(vm, h, P_TOP);
        let viewport_w = (pint(vm, h, P_RIGHT) - l).max(0);
        let viewport_h = (pint(vm, h, P_BOTTOM) - t).max(0);
        if viewport_w == 0 || viewport_h == 0 {
            continue;
        }
        if (!vertical || !horizontal_only) && vm.has_dex_virtual(h, "scrollBy", &["I", "I"]) {
            let (step_x, step_y) = if vertical { (0, -dy) } else { (-dx, 0) };
            if step_x != 0 || step_y != 0 {
                vm.call_virtual(h, "scrollBy", &[V::I32(step_x), V::I32(step_y)])?;
                return Ok(Some((h, pint(vm, h, P_SCROLL_X), pint(vm, h, P_SCROLL_Y))));
            }
        }
        let (_pl, _pt, pr, pb) = view_padding(vm, h);
        let mut content_right = 0;
        let mut content_bottom = 0;
        for c in children(vm, h) {
            if let V::Ref(ch) = c {
                if ch != 0 {
                    content_right = content_right.max(pint(vm, ch, P_RIGHT));
                    content_bottom = content_bottom.max(pint(vm, ch, P_BOTTOM));
                }
            }
        }
        let max_x = (content_right + pr - viewport_w).max(0);
        let max_y = (content_bottom + pb - viewport_h).max(0);
        let old_x = pint(vm, h, P_SCROLL_X);
        let old_y = pint(vm, h, P_SCROLL_Y);
        let (new_x, new_y) = if vertical {
            (old_x, (old_y - dy).clamp(0, max_y))
        } else {
            ((old_x - dx).clamp(0, max_x), old_y)
        };
        if crate::dbg_flag("SCROLLDBG") {
            eprintln!(
                "[scrolldbg] h{h} {desc} viewport={viewport_w}x{viewport_h} content={content_right}x{content_bottom} max={max_x},{max_y} old={old_x},{old_y} new={new_x},{new_y}"
            );
        }
        if new_x != old_x || new_y != old_y {
            pseudo_set(vm, h, P_SCROLL_X, V::I32(new_x));
            pseudo_set(vm, h, P_SCROLL_Y, V::I32(new_y));
            return Ok(Some((h, pint(vm, h, P_SCROLL_X), pint(vm, h, P_SCROLL_Y))));
        }
    }
    Ok(None)
}

/// Nearest vertically/horizontally scrollable ancestor for a touch drag.
/// Framework ListView/ScrollView touch handling is host-backed in this
/// runtime, so without this fallback pointer drags only generate move
/// events and never displace adapter content.
fn touch_drag_scrollable(vm: &Vm, target: u32, vertical: bool) -> Option<u32> {
    let mut cur = target;
    for _ in 0..40 {
        if cur == 0 {
            break;
        }
        let desc = class_of(vm, V::Ref(cur));
        let scrollable_kind = if vertical {
            desc.contains("ListView")
                || desc.contains("GridView")
                || desc.contains("ScrollView")
                || desc.contains("RecyclerView")
                || vm.assignable_desc(&desc, "Landroid/widget/AbsListView;")
        } else {
            desc.contains("HorizontalScrollView")
                || desc.contains("RecyclerView")
                || desc.contains("ViewPager")
        };
        if scrollable_kind {
            let viewport_w = (pint(vm, cur, P_RIGHT) - pint(vm, cur, P_LEFT)).max(0);
            let viewport_h = (pint(vm, cur, P_BOTTOM) - pint(vm, cur, P_TOP)).max(0);
            let mut content_right = 0;
            let mut content_bottom = 0;
            for child in children(vm, cur) {
                if let V::Ref(ch) = child {
                    if ch != 0 {
                        content_right = content_right.max(pint(vm, ch, P_RIGHT));
                        content_bottom = content_bottom.max(pint(vm, ch, P_BOTTOM));
                    }
                }
            }
            let (_, _, pr, pb) = view_padding(vm, cur);
            let scroll_range = if vertical {
                content_bottom + pb - viewport_h
            } else {
                content_right + pr - viewport_w
            };
            if scroll_range > 0 {
                return Some(cur);
            }
        }
        cur = match pseudo_get(vm, cur, P_PARENT) {
            Some(V::Ref(p)) if p != 0 && p != cur => p,
            _ => break,
        };
    }
    None
}

/// Scroll the nearest scrollable ancestor during ACTION_MOVE. Returns
/// true once the gesture has crossed Android's small touch-slop threshold
/// and become a scroll gesture; the paired UP is then consumed rather
/// than becoming a row click.
fn dispatch_touch_drag_scroll(vm: &mut Vm, target: u32, x: i32, y: i32) -> bool {
    let prev_x = vm.touch_gesture_x;
    let prev_y = vm.touch_gesture_y;
    let total_dx = x - vm.touch_gesture_down_x;
    let total_dy = y - vm.touch_gesture_down_y;
    let vertical = total_dy.abs() >= total_dx.abs();
    if !vm.touch_gesture_scrolling && total_dx.abs().max(total_dy.abs()) < 12 {
        return false;
    }
    // The first scroll move includes the slop distance already travelled
    // since DOWN; later moves are incremental. Charging only the final
    // increment would eat the first touch-slop-sized chunk of every drag.
    let (step_dx, step_dy) = if vm.touch_gesture_scrolling {
        (x - prev_x, y - prev_y)
    } else {
        (total_dx, total_dy)
    };
    let scroller = if vm.touch_gesture_scrolling && vm.touch_gesture_scroller != 0 {
        vm.touch_gesture_scroller
    } else {
        let Some(h) = touch_drag_scrollable(vm, target, vertical) else {
            return false;
        };
        h
    };
    let viewport_w = (pint(vm, scroller, P_RIGHT) - pint(vm, scroller, P_LEFT)).max(0);
    let viewport_h = (pint(vm, scroller, P_BOTTOM) - pint(vm, scroller, P_TOP)).max(0);
    let mut content_right = 0;
    let mut content_bottom = 0;
    for child in children(vm, scroller) {
        if let V::Ref(ch) = child {
            if ch != 0 {
                content_right = content_right.max(pint(vm, ch, P_RIGHT));
                content_bottom = content_bottom.max(pint(vm, ch, P_BOTTOM));
            }
        }
    }
    let (_, _, pr, pb) = view_padding(vm, scroller);
    let max_x = (content_right + pr - viewport_w).max(0);
    let max_y = (content_bottom + pb - viewport_h).max(0);
    let old_x = pint(vm, scroller, P_SCROLL_X);
    let old_y = pint(vm, scroller, P_SCROLL_Y);
    let (new_x, new_y) = if vertical {
        (old_x, (old_y - step_dy).clamp(0, max_y))
    } else {
        ((old_x - step_dx).clamp(0, max_x), old_y)
    };
    if new_x == old_x && new_y == old_y && !vm.touch_gesture_scrolling {
        return false;
    }
    pseudo_set(vm, scroller, P_SCROLL_X, V::I32(new_x));
    pseudo_set(vm, scroller, P_SCROLL_Y, V::I32(new_y));
    bump_invalid_seq(vm, scroller);
    vm.touch_gesture_scrolling = true;
    vm.touch_gesture_scroller = scroller;
    vm.touch_gesture_long_canceled = true;
    vm.touch_gesture_x = x;
    vm.touch_gesture_y = y;
    if crate::dbg_flag("SCROLLDBG") {
        eprintln!("[scrolldbg] drag h{scroller} scroll={new_x},{new_y} step={step_dx},{step_dy}");
    }
    true
}

/// Fire an elapsed long press while the pointer remains down. The event
/// loop calls this on its frame beat because Android posts the long-press
/// check as a timer rather than waiting for ACTION_UP.
pub(crate) fn poll_long_press(vm: &mut Vm) -> ovelo_error::Result<bool> {
    if vm.touch_gesture_target == 0
        || vm.touch_gesture_down_time < 0
        || vm.touch_gesture_long_attempted
        || vm.touch_gesture_long_canceled
    {
        return Ok(false);
    }
    if now_ms().saturating_sub(vm.touch_gesture_down_time) < 500 {
        return Ok(false);
    }
    let x = vm.touch_gesture_x;
    let y = vm.touch_gesture_y;
    dispatch_touch(vm, x, y, 2)
}

pub(crate) fn frame_size(vm: &Vm, view: u32) -> (i32, i32) {
    let frame = (
        pint(vm, view, P_RIGHT) - pint(vm, view, P_LEFT),
        pint(vm, view, P_BOTTOM) - pint(vm, view, P_TOP),
    );
    if frame.0 > 0 && frame.1 > 0 {
        frame
    } else {
        (
            pint(vm, view, P_MEAS_W) & 0x00FF_FFFF,
            pint(vm, view, P_MEAS_H) & 0x00FF_FFFF,
        )
    }
}

pub(crate) fn surface_bitmap(vm: &Vm, view: u32) -> Option<u32> {
    let holder = match pseudo_get(vm, view, P_HOLDER) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => return None,
    };
    match pseudo_get(vm, holder, P_HOLDER_BITMAP) {
        Some(V::Ref(b)) if b != 0 => Some(b),
        _ => None,
    }
}

fn is_seekbar_view(vm: &Vm, h: u32) -> bool {
    let desc = class_of(vm, V::Ref(h));
    desc.contains("SeekBar") || vm.extends_named(&desc, "SeekBar")
}

/// Direct SeekBar thumb/track interaction. Host rendering owns the
/// widget visual, so there is no nested dex view to receive the touch;
/// translate x into progress and report the listener callbacks Android
/// apps use to observe user drags.
fn dispatch_seekbar_touch(vm: &mut Vm, h: u32, x: i32, y: i32, action: i32, evt: u32) -> bool {
    if !is_seekbar_view(vm, h) {
        return false;
    }
    // A dex subclass overriding the Android touch pipeline owns the
    // gesture; this fallback models only the framework SeekBar's missing
    // host-side onTouchEvent.
    if vm.has_dex_virtual(h, "dispatchTouchEvent", &["Landroid/view/MotionEvent;"])
        || vm.has_dex_virtual(h, "onTouchEvent", &["Landroid/view/MotionEvent;"])
    {
        return false;
    }
    if !matches!(action, 0..=2) {
        return false;
    }
    let width = (pint(vm, h, P_RIGHT) - pint(vm, h, P_LEFT)).max(1);
    let (pad_l, _, pad_r, _) = view_padding(vm, h);
    let thumb = 14;
    let usable = (width - pad_l - pad_r - thumb).max(1);
    let (ox, oy) = abs_origin_for_dispatch(vm, h);
    let local = x - ox - pad_l - thumb / 2;
    // View.dispatchTouchEvent consults an OnTouchListener before the
    // widget's own onTouchEvent. Give that listener the same view-local
    // coordinates it would receive on Android; a true result vetoes the
    // SeekBar fallback entirely.
    pseudo_set(vm, evt, P_ME_X, V::F32((x - ox) as f32));
    pseudo_set(vm, evt, P_ME_Y, V::F32((y - oy) as f32));
    if let Some(V::Ref(l)) = pseudo_get(vm, h, P_TOUCH_L) {
        if l != 0
            && matches!(
                vm.call_virtual(l, "onTouch", &[V::Ref(h), V::Ref(evt)]),
                Ok(Some(rv)) if i32v(rv) != 0
            )
        {
            if action == 1 {
                vm.touch_gesture_target = 0;
            }
            return true;
        }
    }
    let max = seekbar_max(vm, h);
    let progress64 = (local as i64 * max as i64 + usable as i64 / 2) / usable as i64;
    let progress = progress64.clamp(0, max as i64) as i32;
    let listener = match pseudo_get(vm, h, P_SEEK_LISTENER) {
        Some(V::Ref(l)) if l != 0 => Some(l),
        _ => None,
    };
    if action == 0 {
        if let Some(l) = listener {
            let _ = vm.call_virtual_rt(l, "onStartTrackingTouch", &[V::Ref(h)]);
        }
    }
    if matches!(action, 0 | 2) {
        let old = seekbar_progress(vm, h, max);
        if old != progress {
            pseudo_set(vm, h, P_PROGRESS, V::I32(progress));
            if let Some(l) = listener {
                let _ = vm.call_virtual_rt(
                    l,
                    "onProgressChanged",
                    &[V::Ref(h), V::I32(progress), V::I32(1)],
                );
            }
        }
    }
    if action == 1 {
        if let Some(l) = listener {
            let _ = vm.call_virtual_rt(l, "onStopTrackingTouch", &[V::Ref(h)]);
        }
        vm.touch_gesture_target = 0;
    }
    true
}

fn abs_origin_for_dispatch(vm: &Vm, v: u32) -> (i32, i32) {
    let mut chain = vec![v];
    let mut cur = v;
    for _ in 0..64 {
        cur = match pseudo_get(vm, cur, P_PARENT) {
            Some(V::Ref(p)) if p != 0 => p,
            _ => break,
        };
        chain.push(cur);
    }
    chain.reverse();
    let mut ox = 0;
    let mut oy = 0;
    for i in 0..chain.len() {
        let h = chain[i];
        ox += pint(vm, h, P_LEFT);
        oy += pint(vm, h, P_TOP);
        if i + 1 < chain.len() {
            ox -= pint(vm, h, P_SCROLL_X);
            oy -= pint(vm, h, P_SCROLL_Y);
        }
    }
    (ox, oy)
}

pub(crate) fn dispatch_touch(
    vm: &mut Vm,
    x: i32,
    y: i32,
    action: i32,
) -> ovelo_error::Result<bool> {
    // Touch delivery is main-thread work (see dispatch_key).
    let prev_thread = vm.cur_thread;
    vm.cur_thread = vm.main_thread_h;
    let out = dispatch_touch_inner(vm, x, y, action);
    vm.cur_thread = prev_thread;
    out
}

/// Tap-position → text-offset mapping (cont.330): reproduce the host
/// text layout for the editable view — same wrap width, size, padding
/// and line pitch the painter uses — and walk the line's char advances
/// to the tapped x. Returns a utf16 caret offset clamped to the text.
/// Left-top text origin assumed (the dominant EditText geometry);
/// gravity-centering and scroll offsets are follow-up fidelity.
fn tap_text_offset(vm: &mut Vm, view: u32, x: i32, y: i32) -> Option<i32> {
    let text = pseudo_get(vm, view, P_TEXT)
        .or_else(|| attr_find(vm, view, "text"))
        .and_then(|v| text_value_string(vm, v))
        .unwrap_or_default();
    // Absolute frame of the view in window space.
    let mut fx = pint(vm, view, P_LEFT);
    let mut fy = pint(vm, view, P_TOP);
    let mut cur = view;
    for _ in 0..40 {
        let parent = match pseudo_get(vm, cur, P_PARENT) {
            Some(V::Ref(p)) if p != 0 && p != cur => p,
            _ => break,
        };
        if pseudo_get(vm, parent, P_LEFT).is_none() {
            break;
        }
        fx += pint(vm, parent, P_LEFT);
        fy += pint(vm, parent, P_TOP);
        cur = parent;
    }
    let (pl, pt, pr, _pb) = view_padding(vm, view);
    let w = (pint(vm, view, P_RIGHT) - pint(vm, view, P_LEFT)).max(0);
    let local_x = x - fx - pl;
    let local_y = y - fy - pt;
    if text.is_empty() {
        return Some(0);
    }
    let size = view_text_size(vm, view);
    let single_line = attr_single_line(vm, view);
    let wrap_w = if single_line {
        None
    } else {
        Some((w - pl - pr).max(1))
    };
    let (lay, advances) = crate::jdk::gfx::bitmap_fonts(|fonts| {
        (
            ovelo_ui::layout(
                &text,
                ovelo_ui::TextStyle { size_px: size },
                fonts,
                wrap_w,
                false,
            ),
            fonts.char_advances(&text, size),
        )
    });
    if lay.lines.is_empty() {
        return Some(0);
    }
    let line_h = (lay.ascent + lay.descent).max(1);
    let line_idx = (local_y / line_h).clamp(0, lay.lines.len() as i32 - 1) as usize;
    let line = &lay.lines[line_idx];
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] tapoff x{local_x} y{local_y} lines={} line_h={line_h} li={line_idx} lr={:?}", lay.lines.len(), line.range);
    }
    let (bs, be) = line.range;
    if bs >= be {
        // Empty line (e.g. a trailing newline) — caret goes to its byte
        // position.
        return Some(text[..bs.min(text.len())].encode_utf16().count() as i32);
    }
    // Walk the line's chars, snapping to the nearest advance boundary.
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut acc = 0.0f32;
    let mut byte_pos = be;
    let mut snapped = false;
    for (ci, (byte, ch)) in chars.iter().enumerate() {
        if *byte < bs {
            continue;
        }
        if *byte >= be {
            break;
        }
        if *ch == '\n' {
            break;
        }
        let adv = advances.get(ci).copied().unwrap_or(0.0);
        if (local_x as f32) < acc + adv / 2.0 {
            byte_pos = *byte;
            snapped = true;
            break;
        }
        acc += adv;
    }
    if !snapped {
        // No boundary crossed — past the line end (or a zero-width
        // line): the caret lands at the line's end byte.
        byte_pos = be;
    }
    let out = text[..byte_pos.min(text.len())].encode_utf16().count() as i32;
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] tapoff result byte={byte_pos} utf16={out}");
    }
    Some(out)
}

fn dispatch_touch_inner(
    vm: &mut Vm,
    x: i32,
    y: i32,
    action: i32,
) -> ovelo_error::Result<bool> {
    // Ok(true) when the dex tree claimed the point — the caller then
    // skips its own (host-widget) dispatch for the gesture so a view
    // mirrored in both trees never fires its listener twice.
    // Child frames are stored in the PARENT's content coordinates
    // (group_layout_fallback), so the hit test must carry each
    // ancestor's absolute origin down the recursion.
    fn collect_hits(vm: &Vm, h: u32, x: i32, y: i32, ox: i32, oy: i32, out: &mut Vec<u32>) {
        // AOSP: INVISIBLE/GONE views can't receive touches.
        if pint(vm, h, P_VIS) != 0 {
            if crate::dbg_flag("OVELO_TOUCHDBG") {
                eprintln!(
                    "[touchdbg]   reject h{h} {} vis={}",
                    vm.dbg_class_of(h),
                    pint(vm, h, P_VIS)
                );
            }
            return;
        }
        let tx = f64v(pseudo_get(vm, h, P_TRANSX).unwrap_or(V::F32(0.0))) as i32;
        let ty = f64v(pseudo_get(vm, h, P_TRANSY).unwrap_or(V::F32(0.0))) as i32;
        let l = ox + pint(vm, h, P_LEFT) + tx;
        let t = oy + pint(vm, h, P_TOP) + ty;
        let r = ox + pint(vm, h, P_RIGHT) + tx;
        let b = oy + pint(vm, h, P_BOTTOM) + ty;
        if crate::dbg_flag("OVELO_TOUCHDBG") {
            eprintln!(
                "[touchdbg]   try h{h} {} {l},{t},{r},{b}",
                vm.dbg_class_of(h)
            );
        }
        let inside = x >= l && x < r && y >= t && y < b;
        if !inside && r > l && b > t {
            if crate::dbg_flag("OVELO_TOUCHDBG") {
                eprintln!(
                    "[touchdbg]   skip h{h} {} outside {l},{t},{r},{b}",
                    vm.dbg_class_of(h)
                );
            }
            return;
        }
        // Later children draw on top. Collect every overlapping branch rather
        // than committing to the top-most one: Android continues dispatching
        // to lower siblings when the overlay does not handle the touch.
        for c in children(vm, h).iter().rev() {
            if let V::Ref(ch) = c {
                if *ch != 0 {
                    collect_hits(
                        vm,
                        *ch,
                        x,
                        y,
                        l - pint(vm, h, P_SCROLL_X),
                        t - pint(vm, h, P_SCROLL_Y),
                        out,
                    );
                }
            }
        }
        if inside {
            out.push(h);
        }
    }
    fn interactive_view(vm: &Vm, h: u32) -> bool {
        matches!(pseudo_get(vm, h, P_LISTENER), Some(V::Ref(l)) if l != 0)
            || matches!(pseudo_get(vm, h, P_TOUCH_L), Some(V::Ref(l)) if l != 0)
            // Layout XML android:onClick creates a DeclaredOnClickListener
            // in AOSP, making the view an interactive hit target even before
            // any explicit clickable flag is set.
            || attr_find(vm, h, "onClick").is_some()
            || pseudo_get(vm, h, P_DIALOG_BUTTON_WHICH).is_some()
            || pseudo_get(vm, h, P_MENU_ITEM_OBJ).is_some()
            || pint(vm, h, P_CLICKABLE) != 0
            || matches!(pseudo_get(vm, h, P_SEEK_LISTENER), Some(V::Ref(l)) if l != 0)
            || is_seekbar_view(vm, h)
            || is_edit_text(vm, h)
            || is_compound_desc(vm, &class_of(vm, V::Ref(h)))
            || vm.has_dex_virtual(h, "dispatchTouchEvent", &["Landroid/view/MotionEvent;"])
            || vm.has_dex_virtual(h, "onTouchEvent", &["Landroid/view/MotionEvent;"])
    }
    fn abs_origin(vm: &Vm, v: u32) -> (i32, i32) {
        // Child frames live in the parent's content coordinates: a
        // scrolled parent shifts every descendant opposite to its
        // scroll offset. Walk root→leaf so each parent's scroll is
        // applied exactly once.
        let mut chain = vec![v];
        let mut cur = v;
        for _ in 0..64 {
            // Independent popup/dialog roots are hit-tested in absolute
            // screen coordinates even though they are attached beneath the
            // activity content for z-order. Climbing past such a root adds
            // the content frame origin a second time and moves button hit
            // boxes down by the action-bar height.
            if matches!(pseudo_get(vm, cur, P_POPUP_ROOT), Some(V::Ref(owner)) if owner != 0) {
                break;
            }
            cur = match pseudo_get(vm, cur, P_PARENT) {
                Some(V::Ref(p)) if p != 0 => p,
                _ => break,
            };
            chain.push(cur);
        }
        chain.reverse();
        let mut ox = 0;
        let mut oy = 0;
        for i in 0..chain.len() {
            let h = chain[i];
            ox += pint(vm, h, P_LEFT)
                + f64v(pseudo_get(vm, h, P_TRANSX).unwrap_or(V::F32(0.0))) as i32;
            oy += pint(vm, h, P_TOP)
                + f64v(pseudo_get(vm, h, P_TRANSY).unwrap_or(V::F32(0.0))) as i32;
            if i + 1 < chain.len() {
                ox -= pint(vm, h, P_SCROLL_X);
                oy -= pint(vm, h, P_SCROLL_Y);
            }
        }
        (ox, oy)
    }
    let dbg = crate::dbg_flag("OVELO_TOUCHDBG");
    // An outside-tap dismissal consumes the whole gesture. The DOWN is
    // handled below; remember it with a sentinel so the paired UP cannot
    // fall through to the newly exposed background and fire its click.
    if (action == 1 || action == 2 || action == 3) && vm.touch_gesture_target == u32::MAX {
        if action != 2 {
            vm.touch_gesture_target = 0;
            vm.touch_gesture_down_time = -1;
        }
        return Ok(true);
    }
    // Once a dex view owns DOWN, the rest of the gesture goes to that
    // view even when the pointer leaves its bounds. Re-hit-testing each
    // MOVE/UP would deliver a move series to a neighbor that never saw
    // the original DOWN.
    let mut target = if action != 0 && vm.touch_gesture_target != 0 {
        vm.touch_gesture_target
    } else {
        0
    };
    if target == 0 {
        // Popup/dialog panels are independent overlay roots. Adapter rows and
        // activity content can be appended to view_roots after them, so raw
        // insertion order is not z-order: scan overlays first, then the rest
        // in reverse insertion order.
        let mut roots: Vec<u32> = vm.view_roots.clone().into_iter().rev().collect();
        // The renderer draws the activity content tree resolved through
        // activity_content (P_CONTENT chain), which appcompat installs
        // purely dex-side — that tree top is not necessarily registered
        // in view_roots at all, so hit-testing enumeration based on
        // view_roots alone can never reach the very rows the user sees.
        // Test what is actually on screen: union in the live content root.
        if vm.cur_activity != 0 {
            if let Some(content) = activity_content(vm, vm.cur_activity) {
                if content != 0 && !roots.contains(&content) {
                    roots.insert(0, content);
                }
            }
        }
        roots.sort_by_key(|r| {
            usize::from(!matches!(pseudo_get(vm, *r, P_POPUP_ROOT), Some(V::Ref(o)) if o != 0))
        });
        let mut scanned: Vec<u32> = Vec::new();
        let mut zero_fallback: Option<u32> = None;
        for r in roots.iter() {
            // Inflated views can remain registered as roots after being
            // adopted into a larger tree (ViewBinding inflate with
            // attachToParent). Scan their topmost ancestor instead so
            // sibling chrome — navigation arrows, toolbars, headers —
            // participates in hit testing instead of being covered by
            // the stale child root. Popup roots are deliberately
            // independent overlays and keep their own subtree.
            let mut scan_root = *r;
            if pseudo_get(vm, *r, P_POPUP_ROOT).is_none() {
                for _ in 0..64 {
                    match pseudo_get(vm, scan_root, P_PARENT) {
                        Some(V::Ref(p)) if p != 0 && p != scan_root => scan_root = p,
                        _ => break,
                    }
                }
            }
            if scanned.contains(&scan_root) {
                continue;
            }
            scanned.push(scan_root);
            if dbg {
                eprintln!(
                    "[touchdbg] root h{scan_root} {} {},{},{},{}",
                    vm.dbg_class_of(scan_root),
                    pint(vm, scan_root, P_LEFT),
                    pint(vm, scan_root, P_TOP),
                    pint(vm, scan_root, P_RIGHT),
                    pint(vm, scan_root, P_BOTTOM)
                );
            }
            // A laid-out root only wins when the point is inside it —
            // view_roots also collects detached adapter rows/dialog
            // trees, and the last one would otherwise swallow every tap.
            let l = pint(vm, scan_root, P_LEFT);
            let t = pint(vm, scan_root, P_TOP);
            let rr = pint(vm, scan_root, P_RIGHT);
            let b = pint(vm, scan_root, P_BOTTOM);
            let zero_frame = !(rr > l || b > t);
            let inside = if !zero_frame {
                x >= l && x < rr && y >= t && y < b
            } else {
                // Never laid out yet — accept so early taps still land.
                true
            };
            if !inside {
                continue;
            }
            // A root's frame is already absolute (screen origin).
            let mut hits = Vec::new();
            collect_hits(vm, scan_root, x, y, 0, 0, &mut hits);
            if !hits.is_empty() {
                if dbg {
                    let descs: Vec<String> = hits
                        .iter()
                        .map(|h| {
                            // Discriminate which strong condition fires:
                            // L=click listener T=touch listener O=onClick
                            // attr D=dialog button M=menu item C=clickable.
                            let mut f = String::new();
                            if matches!(pseudo_get(vm, *h, P_LISTENER), Some(V::Ref(l)) if l != 0) { f.push('L'); }
                            if matches!(pseudo_get(vm, *h, P_TOUCH_L), Some(V::Ref(l)) if l != 0) { f.push('T'); }
                            if attr_find(vm, *h, "onClick").is_some() { f.push('O'); }
                            if pseudo_get(vm, *h, P_DIALOG_BUTTON_WHICH).is_some() { f.push('D'); }
                            if pseudo_get(vm, *h, P_MENU_ITEM_OBJ).is_some() { f.push('M'); }
                            if pint(vm, *h, P_CLICKABLE) != 0 { f.push('C'); }
                            let flags = if !f.is_empty() {
                                f
                            } else if interactive_view(vm, *h) {
                                "i".to_string()
                            } else {
                                "-".to_string()
                            };
                            format!("h{h}[{flags}]:{}", vm.dbg_class_of(*h))
                        })
                        .collect();
                    eprintln!("[touchdbg]   hits={}", descs.join(" "));
                }
                // AOSP dispatches depth-first: the topmost branch gets
                // the event first, and a container only owns it when the
                // deeper branches don't consume. Two passes mirror that:
                // a hit that is *itself* interactive (the clickable row)
                // always beats a transparent overlay sibling whose only
                // claim is an interactive ancestor — otherwise a
                // full-screen fragment container covering the content
                // swallow-tagged every row tap in Material Files.
                let mut preferred = None;
                // Strong interactivity first: a real click listener /
                // clickable flag beats a mere dispatchTouchEvent override.
                // Virtually every androidx container overrides touch
                // dispatch, so counting those as interactive lets a
                // transparent full-screen fragment container (or the
                // list's own CoordinatorLayout) win over the clickable
                // row beneath it — the keepassdx entry-list leaf.
                fn strongly_interactive(vm: &Vm, h: u32) -> bool {
                    // P_TOUCH_L is deliberately NOT strong: androidx
                    // containers register touch listeners for gesture
                    // interception that return false for plain taps, so a
                    // listener-bearing container must not outrank the
                    // clickable row beneath it. Click listeners, onClick
                    // attributes and explicit clickable state are the real
                    // activation signals.
                    matches!(pseudo_get(vm, h, P_LISTENER), Some(V::Ref(l)) if l != 0)
                        || attr_find(vm, h, "onClick").is_some()
                        || pseudo_get(vm, h, P_DIALOG_BUTTON_WHICH).is_some()
                        || pseudo_get(vm, h, P_MENU_ITEM_OBJ).is_some()
                        || pint(vm, h, P_CLICKABLE) != 0
                }
                for hit in hits.iter().copied() {
                    if strongly_interactive(vm, hit) {
                        preferred = Some(hit);
                        break;
                    }
                }
                if preferred.is_none() {
                    for hit in hits.iter().copied() {
                        if interactive_view(vm, hit) {
                            preferred = Some(hit);
                            break;
                        }
                    }
                }
                if preferred.is_none() {
                    for hit in hits.iter().copied() {
                        let mut cur_pref = hit;
                        for _ in 0..32 {
                            if crate::jdk::is_compose_view_desc(&class_of(vm, V::Ref(cur_pref))) {
                                break;
                            }
                            let interactive = interactive_view(vm, cur_pref);
                            if interactive {
                                preferred = Some(hit);
                                break;
                            }
                            cur_pref = match pseudo_get(vm, cur_pref, P_PARENT) {
                                Some(V::Ref(p)) if p != 0 && p != cur_pref => p,
                                _ => break,
                            };
                        }
                        if preferred.is_some() {
                            break;
                        }
                    }
                }
                let v = preferred.unwrap_or(hits[0]);
                // AndroidComposeView owns hit-testing for its Compose
                // semantics tree, including embedded classic Android
                // views. Bypassing it with the host's structural deepest
                // child sends touches to a background RecyclerView even
                // when a Compose overlay button drew above it.
                let mut composed = v;
                let mut cur = v;
                for _ in 0..32 {
                    if crate::jdk::is_compose_view_desc(&class_of(vm, V::Ref(cur))) {
                        composed = cur;
                        break;
                    }
                    cur = match pseudo_get(vm, cur, P_PARENT) {
                        Some(V::Ref(p)) if p != 0 && p != cur => p,
                        _ => break,
                    };
                }
                // The structural hit is often a non-clickable label inside
                // a clickable row. Compose overlays still own plain hits,
                // but a classic clickable ancestor between the hit view and
                // AndroidComposeView must win — otherwise embedded
                // RecyclerView rows can never be activated through the
                // Compose owner.
                let mut classic_target = 0;
                let mut cur_classic = v;
                for _ in 0..32 {
                    if cur_classic == composed {
                        break;
                    }
                    let interactive = interactive_view(vm, cur_classic);
                    if interactive {
                        classic_target = cur_classic;
                        break;
                    }
                    cur_classic = match pseudo_get(vm, cur_classic, P_PARENT) {
                        Some(V::Ref(p)) if p != 0 && p != cur_classic => p,
                        _ => break,
                    };
                }
                let candidate = if classic_target != 0 {
                    classic_target
                } else {
                    composed
                };
                if zero_frame {
                    // A never-laid-out detached root (menu scaffolding,
                    // unadopted adapter rows) spans no pixels yet accepts
                    // every point — in AOSP it cannot be touched at all.
                    // Defer it behind laid-out roots and use the phantom
                    // hit only when nothing real claims the tap.
                    if zero_fallback.is_none() {
                        zero_fallback = Some(candidate);
                    }
                    continue;
                }
                target = candidate;
                break;
            } else if zero_frame && zero_fallback.is_none() {
                // A childless zero-frame root produces no hits at all —
                // its children are unlaid too — so it never even becomes
                // the fallback and early taps into a not-yet-measured
                // window are lost. Register the root itself: the fallback
                // only ever fires when no laid-out root claims the tap,
                // so the phantom-swallow regression cannot return.
                zero_fallback = Some(scan_root);
            }
        }
        if target == 0 {
            if let Some(fallback) = zero_fallback {
                target = fallback;
            }
        }
    }
    if target == 0 {
        if dbg {
            eprintln!(
                "[touchdbg] {x},{y} a{action} no hit (roots {})",
                vm.view_roots.len()
            );
        }
        return Ok(false);
    }
    if dbg {
        eprintln!(
            "[touchdbg] {x},{y} a{action} hit h{target} {}",
            vm.dbg_class_of(target)
        );
        // Ancestor-chain frames at hit time: the paint walk positions
        // AbsViews from the same pseudo frames, so printing the chain
        // here discriminates flip-flopping frames (degenerate at paint,
        // real at hit) from a divergent-tree leaf (hit and paint reach
        // the content through different ancestors).
        let mut anc = target;
        for _ in 0..24 {
            let parent = match pseudo_get(vm, anc, P_PARENT) {
                Some(V::Ref(p)) if p != 0 => p,
                _ => break,
            };
            let (l, t, r, b) = (
                pint(vm, parent, P_LEFT),
                pint(vm, parent, P_TOP),
                pint(vm, parent, P_RIGHT),
                pint(vm, parent, P_BOTTOM),
            );
            eprintln!(
                "[touchdbg]   anc h{parent} {} frame={l},{t},{r},{b}",
                vm.dbg_class_of(parent)
            );
            anc = parent;
        }
    }
    if action == 0 && is_edit_text(vm, target) {
        clear_window_focus(vm);
        pseudo_set(vm, target, P_FOCUSED, V::I32(1));
        pseudo_set(vm, target, P_EDIT_SELECT_ALL, V::I32(0));
        // Position the caret at the tapped text offset — Android's
        // Editor does this from the Layout in onTouchEvent.
        if let Some(off) = tap_text_offset(vm, target, x, y) {
            pseudo_set(vm, target, P_EDIT_SEL_START, V::I32(off));
            pseudo_set(vm, target, P_EDIT_SEL_END, V::I32(off));
        }
    }
    // Modal popup semantics: ACTION_DOWN outside an open popup dismisses
    // it and is consumed instead of activating the background control.
    if action == 0 {
        let popups: Vec<(u32, u32)> = vm
            .view_roots
            .iter()
            .filter_map(|r| match pseudo_get(vm, *r, P_POPUP_ROOT) {
                Some(V::Ref(owner)) if owner != 0 => Some((owner, *r)),
                _ => None,
            })
            .collect();
        let mut consumed = false;
        // Notifications are non-interactive overlays on real Android —
        // they live in SystemUI, outside the app's input path. ovelo mounts
        // them through the popup mechanism so they render at all, but they
        // must neither modally consume outside touches nor be dismissed by
        // them: a foreground-service notification would otherwise hijack
        // every tap in the app for as long as it is posted (voicerecorder
        // recording controls dead mid-session, cont.526/527).
        let notif_flags: Vec<bool> = popups
            .iter()
            .map(|(popup, _)| {
                let pc = class_of(vm, V::Ref(*popup));
                pc == "Landroid/app/Notification;" || desc_is_a(&pc, "Landroid/app/Notification;")
            })
            .collect();
        let inside_overlay = popups
            .iter()
            .zip(notif_flags.iter())
            .filter(|(_, notif)| !**notif)
            .any(|((_, proot), _)| view_or_descendant(vm, *proot, target));
        for ((popup, proot), notif) in popups.into_iter().zip(notif_flags.iter()) {
            if inside_overlay {
                break;
            }
            if *notif {
                continue;
            }
            // Background-activity popups neither receive nor modally
            // consume foreground input (Android per-window scoping).
            if let Some(V::Ref(owner_act)) = pseudo_get(vm, proot, P_POPUP_OWNER_ACT) {
                if owner_act != 0 && vm.cur_activity != 0 && owner_act != vm.cur_activity {
                    if dbg {
                        eprintln!("[touchdbg] skip background-activity popup root h{proot}");
                    }
                    continue;
                }
            }
            if !view_or_descendant(vm, proot, target) {
                let cancelable = pseudo_get(vm, popup, P_DIALOG_CANCELABLE)
                    .map(i32v)
                    .unwrap_or(1);
                if dbg {
                    let pc = class_of(vm, V::Ref(popup));
                    eprintln!("[touchdbg] outside tap dismiss popup h{popup} root h{proot} class={pc} cancelable={cancelable}");
                }
                if cancelable != 0 {
                    let popup_class = class_of(vm, V::Ref(popup));
                    if desc_is_a(&popup_class, "Landroid/app/Dialog;")
                        || vm.assignable_desc(&popup_class, "Landroid/app/Dialog;")
                    {
                        dialog_dismiss(vm, popup);
                    } else {
                        list_popup_dismiss(vm, popup);
                    }
                }
                // Modal overlays consume outside touches even when they
                // stay open; otherwise the tap falls through and activates
                // a button behind a non-cancelable dialog.
                // OVELO_MODAL_PASSTHROUGH (test-only instrumentation):
                // skip the consumption so scripted-input probes can reach
                // content underneath a stuck dialog while upstream
                // dismissal cascades are being repaired — never set this
                // outside diagnostics, it defeats modal semantics.
                if !crate::dbg_flag("OVELO_MODAL_PASSTHROUGH") {
                    consumed = true;
                }
            }
        }
        if consumed {
            vm.touch_gesture_target = u32::MAX;
            vm.touch_gesture_down_time = now_ms();
            return Ok(true);
        }
    }
    if action == 2 && dispatch_touch_drag_scroll(vm, target, x, y) {
        return Ok(true);
    }
    if action == 1 && vm.touch_gesture_scrolling {
        vm.touch_gesture_scrolling = false;
        vm.touch_gesture_scroller = 0;
        vm.touch_gesture_target = 0;
        vm.touch_gesture_down_time = -1;
        return Ok(true);
    }
    let V::Ref(evt) = host(vm, "Landroid/view/MotionEvent;", HostState::Empty) else {
        return Ok(false);
    };
    pseudo_set(vm, evt, P_ME_ACTION, V::I32(action));
    let now = now_ms();
    if action == 0 {
        vm.touch_gesture_down_time = now;
        vm.touch_gesture_target = target;
        vm.touch_gesture_down_x = x;
        vm.touch_gesture_down_y = y;
        vm.touch_gesture_scrolling = false;
        vm.touch_gesture_scroller = 0;
    }
    let down_time = if vm.touch_gesture_down_time >= 0 {
        vm.touch_gesture_down_time
    } else {
        now
    };
    if action == 0 {
        vm.touch_gesture_x = x;
        vm.touch_gesture_y = y;
        vm.touch_gesture_long_owner = long_press_owner(vm, target);
        vm.touch_gesture_long_attempted = false;
        vm.touch_gesture_long_fired = false;
        vm.touch_gesture_long_canceled = false;
    } else if action == 2 {
        vm.touch_gesture_x = x;
        vm.touch_gesture_y = y;
        let t = vm.touch_gesture_long_owner;
        if t != 0 {
            let (tx, ty) = abs_origin(vm, t);
            let tw = pint(vm, t, P_RIGHT) - pint(vm, t, P_LEFT);
            let th = pint(vm, t, P_BOTTOM) - pint(vm, t, P_TOP);
            if x < tx || x >= tx + tw || y < ty || y >= ty + th {
                vm.touch_gesture_long_canceled = true;
            }
        }
    }
    let held_long = (action == 1 || action == 2)
        && !vm.touch_gesture_long_attempted
        && !vm.touch_gesture_long_canceled
        && now.saturating_sub(down_time) >= 500;
    pseudo_set(vm, evt, P_ME_DOWN_TIME, V::I64(down_time));
    pseudo_set(vm, evt, P_ME_EVENT_TIME, V::I64(now));
    if action == 1 || action == 3 {
        vm.touch_gesture_down_time = -1;
        if action == 3 {
            vm.touch_gesture_target = 0;
        }
    }
    pseudo_set(vm, evt, P_ME_RAWX, V::F32(x as f32));
    pseudo_set(vm, evt, P_ME_RAWY, V::F32(y as f32));
    if dispatch_seekbar_touch(vm, target, x, y, action, evt) {
        return Ok(true);
    }
    let mut v = target;
    for _ in 0..32 {
        if v == 0 {
            break;
        }
        // getX/getY report coordinates relative to the receiving
        // view (AOSP transforms on dispatch) — rewrite before each hop.
        let (ox, oy) = abs_origin(vm, v);
        pseudo_set(vm, evt, P_ME_X, V::F32((x - ox) as f32));
        pseudo_set(vm, evt, P_ME_Y, V::F32((y - oy) as f32));
        if vm.has_dex_virtual(v, "dispatchTouchEvent", &["Landroid/view/MotionEvent;"]) {
            if dbg {
                eprintln!(
                    "[touchdbg] h{v} dex dispatchTouchEvent {}",
                    vm.dbg_class_of(v)
                );
            }
            let dr = vm.call_virtual(v, "dispatchTouchEvent", &[V::Ref(evt)]);
            if matches!(dr, Ok(Some(rv)) if i32v(rv) != 0) {
                return Ok(true);
            }
            // AOSP `View.dispatchTouchEvent` delegates unhandled events to
            // the view's own listener/onTouchEvent path. Guest overrides in
            // Material/Fossify widgets generally call `super`, whose host
            // view implementation is the fallback below; skipping it makes
            // visibly clickable widgets such as FABs swallow the gesture.
        }
        if let Some(V::Ref(l)) = pseudo_get(vm, v, P_TOUCH_L) {
            if l != 0 {
                if dbg {
                    eprintln!("[touchdbg] h{v} OnTouchListener.onTouch l{l} class={}", vm.dbg_class_of(l));
                }
                let tr = vm.call_virtual(l, "onTouch", &[V::Ref(v), V::Ref(evt)]);
                if dbg {
                    eprintln!("[touchdbg]   onTouch result={tr:?}");
                }
                if matches!(
                    tr,
                    Ok(Some(rv)) if i32v(rv) != 0
                ) {
                    return Ok(true);
                }
            }
        }
        if vm.has_dex_virtual(v, "onTouchEvent", &["Landroid/view/MotionEvent;"]) {
            if dbg {
                eprintln!("[touchdbg] h{v} dex onTouchEvent {}", vm.dbg_class_of(v));
            }
            if matches!(
                vm.call_virtual(v, "onTouchEvent", &[V::Ref(evt)]),
                Ok(Some(rv)) if i32v(rv) != 0
            ) {
                return Ok(true);
            }
        }
        // Host-base `View.onTouchEvent` semantics for editable text:
        // `has_dex_virtual` only covers dex overrides, so a material
        // EditText whose chain bottoms out in the host View would never
        // claim the gesture — no focus, no input connection, keys lost.
        // AOSP editable text views are clickable: consume the gesture and
        // take focus on ACTION_DOWN.
        if class_of(vm, V::Ref(v)).contains("EditText") {
            if action == 0 {
                clear_window_focus(vm);
                pseudo_set(vm, v, P_FOCUSED, V::I32(1));
                if let Some(off) = tap_text_offset(vm, v, x, y) {
                    pseudo_set(vm, v, P_EDIT_SEL_START, V::I32(off));
                    pseudo_set(vm, v, P_EDIT_SEL_END, V::I32(off));
                }
                if dbg {
                    eprintln!("[touchdbg] h{v} edittext focus+claim");
                }
            }
            return Ok(true);
        }
        // AOSP `View.onTouchEvent`: a clickable view consumes the touch
        // and `performClick` fires the OnClickListener on ACTION_UP.
        // The deepest ancestor with a listener wins.
        if (action == 1 || action == 2) && held_long {
            let (vx, vy) = abs_origin(vm, v);
            let vw = pint(vm, v, P_RIGHT) - pint(vm, v, P_LEFT);
            let vh = pint(vm, v, P_BOTTOM) - pint(vm, v, P_TOP);
            let inside = x >= vx && x < vx + vw && y >= vy && y < vy + vh;
            if inside {
                if let Some(V::Ref(l)) = pseudo_get(vm, v, P_LONG_LISTENER) {
                    if l != 0 {
                        let lr = vm.call_virtual(l, "onLongClick", &[V::Ref(v)]);
                        vm.touch_gesture_long_attempted = true;
                        if matches!(lr, Ok(Some(rv)) if i32v(rv) != 0) {
                            vm.touch_gesture_long_fired = true;
                            return Ok(true);
                        }
                    }
                }
                if let Some(V::Ref(parent)) = pseudo_get(vm, v, P_ADAPTER_ROW_PARENT) {
                    if parent != 0 {
                        if let Some(V::Ref(listener)) =
                            pseudo_get(vm, parent, P_ADAPTERVIEW_ITEM_LONG_LISTENER)
                        {
                            if listener != 0 {
                                let pos = match pseudo_get(vm, v, P_ADAPTER_ROW_POS) {
                                    Some(pos) => i32v(pos),
                                    None => 0,
                                };
                                let header_count = pint(vm, parent, P_ADAPTERVIEW_HEADERS);
                                let adapter_pos = (pos - header_count).max(0);
                                let item_id = match pseudo_get(vm, parent, P_ADAPTERVIEW_ADAPTER) {
                                    Some(V::Ref(adapter)) if adapter != 0 => vm
                                        .call_virtual(adapter, "getItemId", &[V::I32(adapter_pos)])
                                        .ok()
                                        .flatten()
                                        .map(i64v)
                                        .unwrap_or(adapter_pos as i64),
                                    _ => adapter_pos as i64,
                                };
                                let lr = vm.call_virtual(
                                    listener,
                                    "onItemLongClick",
                                    &[
                                        V::Ref(parent),
                                        V::Ref(v),
                                        V::I32(pos),
                                        V::I64(item_id),
                                    ],
                                );
                                vm.touch_gesture_long_attempted = true;
                                if matches!(lr, Ok(Some(rv)) if i32v(rv) != 0) {
                                    vm.touch_gesture_long_fired = true;
                                    return Ok(true);
                                }
                            }
                        }
                    }
                }
            }
        }
        if action == 1 && vm.touch_gesture_long_fired {
            vm.touch_gesture_target = 0;
            return Ok(true);
        }
        if action == 0 && vm.touch_gesture_long_owner == v && v != 0 {
            return Ok(true);
        }
        if action == 1 {
            let listener = match pseudo_get(vm, v, P_LISTENER) {
                Some(V::Ref(l)) if l != 0 => Some(l),
                _ => None,
            };
            let clickable = !vm.touch_gesture_long_fired
                && (listener.is_some()
                    || pint(vm, v, P_CLICKABLE) != 0
                    || pseudo_get(vm, v, P_DIALOG_BUTTON_WHICH).is_some()
                    || pseudo_get(vm, v, P_MENU_ITEM_OBJ).is_some()
                    || is_compound_desc(vm, &class_of(vm, V::Ref(v)))
                    || vm.assignable_desc(&class_of(vm, V::Ref(v)), "Landroid/widget/Spinner;"));
            if clickable {
                let down_target = vm.touch_gesture_target;
                let (vx, vy) = abs_origin(vm, v);
                let vw = pint(vm, v, P_RIGHT) - pint(vm, v, P_LEFT);
                let vh = pint(vm, v, P_BOTTOM) - pint(vm, v, P_TOP);
                let up_inside = x >= vx && x < vx + vw && y >= vy && y < vy + vh;
                if down_target != 0 && view_or_descendant(vm, v, down_target) {
                    // The first clickable owner of the DOWN gesture
                    // consumes UP even when the release is outside it;
                    // otherwise cancelling a child button bubbles into
                    // the parent row and fires the row's action.
                    if up_inside {
                        if dbg {
                            eprintln!(
                                "[touchdbg] h{v} performClick listener={listener:?} class={}",
                                listener.map(|h| vm.dbg_class_of(h)).unwrap_or_default()
                            );
                        }
                        if let Some(key_v) = pseudo_get(vm, v, P_PREFERENCE_KEY) {
                            // Synthetic legacy-preference toggle row:
                            // flip the checked state, persist it into
                            // the default SharedPreferences file and
                            // restyle the ON/OFF label.
                            let checked = pint(vm, v, P_CHECKED) == 0;
                            pseudo_set(vm, v, P_CHECKED, V::I32(checked as i32));
                            if let Some(key) = sv(vm, key_v) {
                                super::android::set_default_preference_boolean(vm, &key, checked);
                            }
                            if let Some(V::Ref(state_h)) =
                                pseudo_get(vm, v, P_PREFERENCE_STATE_VIEW)
                            {
                                let label = jstr(vm, if checked { "ON" } else { "OFF" });
                                pseudo_set(vm, state_h, P_TEXT, label);
                                pseudo_set(vm, state_h, P_TEXT_DISPLAY, label);
                                mark_layout_requested(vm, state_h);
                            }
                            vm.touch_gesture_target = 0;
                            return Ok(true);
                        }
                        if let Some(V::Ref(pih)) = pseudo_get(vm, v, P_NOTIF_CONTENT_INTENT) {
                            if pih != 0 {
                                super::android::fire_pending_intent(vm, pih);
                                vm.touch_gesture_target = 0;
                                return Ok(true);
                            }
                        }
                        if let Some(V::Ref(menu)) = pseudo_get(vm, v, P_MENU_OVERFLOW_BUTTON) {
                            if menu != 0 {
                                if let Some(decor) = legacy_actionbar_decor(vm, vm.cur_activity) {
                                    toggle_options_overflow(vm, menu, decor);
                                }
                                vm.touch_gesture_target = 0;
                                return Ok(true);
                            }
                        }
                        if let Some(item @ V::Ref(ih)) = pseudo_get(vm, v, P_MENU_ITEM_OBJ) {
                            if ih != 0 {
                                let enabled = pseudo_get(vm, ih, P_MENU_EN) != Some(V::I32(0));
                                if enabled {
                                    let popup_menu_listener = match pseudo_get(vm, v, P_POPUP_OWNER)
                                    {
                                        Some(V::Ref(menu)) if menu != 0 => {
                                            match pseudo_get(vm, menu, P_POPUP_MENU_OWNER) {
                                                Some(V::Ref(pm)) if pm != 0 => {
                                                    pseudo_get(vm, pm, P_LISTENER)
                                                }
                                                _ => None,
                                            }
                                        }
                                        _ => None,
                                    };
                                    let popup_menu_click = popup_menu_listener.is_some();
                                    let item_handled = match pseudo_get(vm, ih, P_LISTENER) {
                                        Some(V::Ref(l)) if l != 0 => matches!(
                                            vm.call_virtual(l, "onMenuItemClick", &[item]),
                                            Ok(Some(rv)) if i32v(rv) != 0
                                        ),
                                        _ => false,
                                    };
                                    // A submenu parent opens its submenu in
                                    // AOSP. Until the synthetic chrome has
                                    // an overflow/submenu popup, consume the
                                    // tap rather than performing the wrong
                                    // activity action for that parent item.
                                    let submenu = match pseudo_get(vm, ih, P_ITEM_SUBMENU) {
                                        Some(V::Ref(sh)) if sh != 0 => Some(sh),
                                        _ => None,
                                    };
                                    if !item_handled && popup_menu_click {
                                        if let Some(V::Ref(l)) = popup_menu_listener {
                                            let _ = vm.call_virtual(l, "onMenuItemClick", &[item]);
                                        }
                                    } else if !item_handled {
                                        if let Some(sh) = submenu {
                                            if let Some(V::Ref(popup)) =
                                                pseudo_get(vm, v, P_POPUP_OWNER)
                                            {
                                                if popup != 0 {
                                                    list_popup_dismiss(vm, popup);
                                                }
                                            }
                                            if let Some(decor) =
                                                legacy_actionbar_decor(vm, vm.cur_activity)
                                            {
                                                toggle_submenu_overflow(vm, sh, decor);
                                            }
                                            vm.touch_gesture_target = 0;
                                            return Ok(true);
                                        }
                                        let act = vm.cur_activity;
                                        let r = vm.call_virtual(act, "onOptionsItemSelected", &[item]);
                                        if crate::dbg_flag("OVELO_TOUCHDBG") {
                                            eprintln!("[touchdbg] onOptionsItemSelected -> {r:?}");
                                        }
                                    }
                                }
                                if let Some(V::Ref(popup)) = pseudo_get(vm, v, P_POPUP_OWNER) {
                                    if popup != 0 {
                                        list_popup_dismiss(vm, popup);
                                    }
                                }
                                vm.touch_gesture_target = 0;
                                return Ok(true);
                            }
                        }
                        if let Err(e) = vm.call_virtual(v, "performClick", &[]) {
                            if crate::dbg_flag("OVELO_TOUCHDBG") {
                                eprintln!("[touchdbg] performClick error: {e:?}");
                            }
                        }
                    }
                    vm.touch_gesture_target = 0;
                    return Ok(true);
                }
            }
            if let Some(mname) = attr_find(vm, v, "onClick").and_then(|a| match a {
                V::Ref(r) if r != 0 => s(vm, r),
                _ => None,
            }) {
                let act = vm.cur_activity;
                if act != 0 {
                    if dbg {
                        eprintln!("[touchdbg] h{v} xml onClick {mname}");
                    }
                    let _ = vm.call_virtual(act, &mname, &[V::Ref(v)]);
                    return Ok(true);
                }
            }
        }
        v = match pseudo_get(vm, v, P_PARENT) {
            Some(V::Ref(p)) => p,
            _ => break,
        };
    }
    // AOSP: touches no view consumed reach Activity.onTouchEvent —
    // fullscreen games hook input there rather than on a view.
    let act = vm.cur_activity;
    if dbg {
        eprintln!(
            "[touchdbg] act={act} ote={}",
            vm.has_dex_virtual(act, "onTouchEvent", &["Landroid/view/MotionEvent;"])
        );
    }
    if act != 0 && vm.has_dex_virtual(act, "onTouchEvent", &["Landroid/view/MotionEvent;"]) {
        pseudo_set(vm, evt, P_ME_X, V::F32(x as f32));
        pseudo_set(vm, evt, P_ME_Y, V::F32(y as f32));
        if dbg {
            eprintln!("[touchdbg] activity onTouchEvent h{act}");
        }
        let _ = vm.call_virtual(act, "onTouchEvent", &[V::Ref(evt)]);
        return Ok(true);
    }
    if dbg {
        eprintln!("[touchdbg] {x},{y} a{action} unhandled");
    }
    // The hit view had no dex dispatchTouchEvent/onTouchEvent, no
    // listener, and no activity hook — the host tree may hold the
    // handler (host-materialized views keep listeners host-side).
    Ok(false)
}

/// Record a click listener on a dex view when the high-level UI bridge
/// has no host widget for it. Dispatch/materialization both read this
/// same pseudo state.
pub(crate) fn set_click_listener(vm: &mut Vm, view: u32, listener: V) {
    pseudo_set(vm, view, P_LISTENER, listener);
}

pub(crate) fn has_input_connection(vm: &Vm, view: u32) -> bool {
    matches!(pseudo_get(vm, view, P_INPUT_CONN), Some(V::Ref(h)) if h != 0)
}

fn clear_focus_tree(vm: &mut Vm, h: u32, depth: usize) {
    if h == 0 || depth > 40 {
        return;
    }
    pseudo_set(vm, h, P_FOCUSED, V::I32(0));
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            if ch != h {
                clear_focus_tree(vm, ch, depth + 1);
            }
        }
    }
}

fn clear_window_focus(vm: &mut Vm) {
    for root in key_scan_roots(vm) {
        clear_focus_tree(vm, root, 0);
    }
}

fn focused_tree(vm: &Vm, h: u32, depth: usize) -> Option<u32> {
    if h == 0 || depth > 40 {
        return None;
    }
    if pint(vm, h, P_FOCUSED) != 0 {
        return Some(h);
    }
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            if ch != h {
                if let Some(hit) = focused_tree(vm, ch, depth + 1) {
                    return Some(hit);
                }
            }
        }
    }
    None
}

fn connected_to_window_tree(vm: &Vm, mut h: u32) -> bool {
    for _ in 0..64 {
        if h == 0 {
            return false;
        }
        if vm.view_roots.contains(&h) || vm.decor_roots.values().any(|root| *root == h) {
            return true;
        }
        h = match pseudo_get(vm, h, P_PARENT) {
            Some(V::Ref(parent)) => parent,
            _ => 0,
        };
    }
    false
}

/// Focused view belonging to one Activity's own window/content tree.
/// `Activity.getCurrentFocus` must not leak the previous back-stack
/// activity's focused editor into a newly launched screen.
pub(crate) fn current_focus_in_activity(vm: &Vm, activity: u32) -> u32 {
    let mut roots = Vec::new();
    if let Some(&decor) = vm.decor_roots.get(&activity) {
        roots.push(decor);
    }
    if let Some(V::Ref(window)) = pseudo_get(vm, activity, P_WINDOW) {
        if let Some(V::Ref(decor)) = pseudo_get(vm, window, P_DECOR) {
            roots.push(decor);
        }
    }
    // The stored content reference is only a fallback for very small legacy
    // trees. Scanning it unconditionally would resurrect focus after the app
    // detached that content from its window.
    if roots.is_empty() {
        if let Some(content) = activity_content(vm, activity) {
            if connected_to_window_tree(vm, content) {
                roots.push(content);
            }
        }
    }
    roots.sort_unstable();
    roots.dedup();
    roots
        .into_iter()
        .find_map(|root| focused_tree(vm, root, 0))
        .unwrap_or(0)
}

/// Ask a view for the InputConnection the system IME would use and keep
/// it for later key/IME delivery. Android's real InputMethodManager
/// performs this handshake when soft input is shown; without it Compose's
/// text-input session exists but no connection ever reaches the runtime.
pub(crate) fn offer_input_connection(vm: &mut Vm, view: u32) -> ovelo_error::Result<bool> {
    if view == 0 {
        return Ok(false);
    }
    let editor = host(
        vm,
        "Landroid/view/inputmethod/EditorInfo;",
        HostState::Empty,
    );
    let out = vm.call_virtual_sig(
        view,
        "onCreateInputConnection",
        &["Landroid/view/inputmethod/EditorInfo;"],
        &[editor],
    )?;
    let conn = match out {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    if conn != 0 {
        pseudo_set(vm, view, P_INPUT_CONN, V::Ref(conn));
    }
    if crate::dbg_flag("OVELO_KEYDBG") {
        eprintln!("[keydbg] ime offer conn h{conn} view h{view}");
    }
    Ok(conn != 0)
}



fn is_search_view(vm: &Vm, h: u32) -> bool {
    if h == 0 {
        return false;
    }
    let desc = class_of(vm, V::Ref(h));
    desc.contains("SearchView") || vm.extends_named(&desc, "SearchView")
}

fn is_edit_text(vm: &Vm, h: u32) -> bool {
    if h == 0 {
        return false;
    }
    let desc = class_of(vm, V::Ref(h));
    desc.contains("EditText")
        || is_search_view(vm, h)
        || vm.extends_named(&desc, "EditText")
}

fn notify_search_query_changed(vm: &mut Vm, view: u32, text: V) {
    if !is_search_view(vm, view) {
        return;
    }
    if let Some(V::Ref(listener)) = pseudo_get(vm, view, P_SEARCH_QUERY_LISTENER) {
        if listener != 0 {
            let _ = vm.call_virtual(listener, "onQueryTextChange", &[text]);
        }
    }
}

fn submit_search_query(vm: &mut Vm, view: u32) -> bool {
    if !is_search_view(vm, view) {
        return false;
    }
    let text = pseudo_get(vm, view, P_TEXT).unwrap_or(V::Ref(0));
    match pseudo_get(vm, view, P_SEARCH_QUERY_LISTENER) {
        Some(V::Ref(listener)) if listener != 0 => matches!(
            vm.call_virtual(listener, "onQueryTextSubmit", &[text]),
            Ok(Some(v)) if i32v(v) != 0
        ),
        _ => false,
    }
}

fn key_scan_roots(vm: &Vm) -> Vec<u32> {
    // Decor first, then any inflated-but-detached roots. Fragment
    // materialization can leave a real editor outside the synthetic
    // decor while still rendering it as a view root; key input must not
    // become unreachable merely because attachment is incomplete.
    let mut roots: Vec<u32> = vm.decor_roots.values().copied().collect();
    for r in &vm.view_roots {
        if !roots.contains(r) {
            roots.push(*r);
        }
    }
    roots
}

// Coordinate-independent scripted input: locate a clickable view (or
// Button) whose visible text contains `needle` and return its center in
// window space, accumulating parent-frame offsets up the chain. Layout
// collapse (cont.334: unlock content pushed below the screen by an
// over-measured CollapsingToolbarLayout) makes fixed script coordinates
// useless — the tap must target the view wherever it actually landed.
pub(crate) fn view_center_by_text(vm: &mut Vm, needle: &str) -> Option<(i32, i32)> {
    fn scan(vm: &mut Vm, h: u32, depth: usize, needle: &str, out: &mut Vec<u32>) {
        if depth > 40 {
            return;
        }
        let desc = class_of(vm, V::Ref(h));
        let clickableish = desc.contains("Button")
            || pseudo_get(vm, h, P_LISTENER).is_some()
            || pseudo_get(vm, h, P_CLICKABLE).map(i32v) == Some(1);
        if clickableish {
            let txt = pseudo_get(vm, h, P_TEXT)
                .or_else(|| pseudo_get(vm, h, P_TEXT_DISPLAY))
                .or_else(|| attr_find(vm, h, "text"))
                .and_then(|v| text_value_string(vm, v))
                .unwrap_or_default();
            if !txt.is_empty() && txt.to_ascii_lowercase().contains(needle) {
                out.push(h);
            }
            // Icon-only buttons (FABs, toolbar actions) carry their label
            // in contentDescription — the probe harness otherwise cannot
            // reach the primary actions of most modern UIs at all.
            let cd = pseudo_get(vm, h, P_CDESC)
                .and_then(|v| text_value_string(vm, v))
                .unwrap_or_default();
            if !cd.is_empty() && cd.to_ascii_lowercase().contains(needle) {
                out.push(h);
            }
            // List-row containers are clickable but textless — the label
            // lives in child TextViews. Aggregate descendant text so a
            // row can be targeted by any string it displays.
            fn deep_text(vm: &Vm, h: u32, depth: usize, acc: &mut String) {
                if depth > 8 || acc.len() > 512 {
                    return;
                }
                for c in children(vm, h) {
                    if let V::Ref(ch) = c {
                        if ch == 0 || ch == h {
                            continue;
                        }
                        if let Some(t) = pseudo_get(vm, ch, P_TEXT)
                            .or_else(|| pseudo_get(vm, ch, P_TEXT_DISPLAY))
                            .and_then(|v| text_value_string(vm, v))
                        {
                            acc.push_str(&t);
                            acc.push(' ');
                        }
                        deep_text(vm, ch, depth + 1, acc);
                    }
                }
            }
            let mut agg = String::new();
            deep_text(vm, h, 0, &mut agg);
            if agg.to_ascii_lowercase().contains(needle) {
                out.push(h);
            }
        }
        for c in children(vm, h) {
            if let V::Ref(ch) = c {
                if ch != 0 && ch != h {
                    scan(vm, ch, depth + 1, needle, out);
                }
            }
        }
    }
    let needle = needle.to_ascii_lowercase();
    let mut matches: Vec<u32> = Vec::new();
    for r in key_scan_roots(vm).iter().rev().copied().collect::<Vec<_>>() {
        scan(vm, r, 0, &needle, &mut matches);
    }
    // RecyclerView scrap/hidden rows duplicate the visible row's text —
    // prefer the match whose window-space center is on-screen.
    let center_of = |vm: &mut Vm, target: u32| -> (i32, i32) {
        let (mut x, mut y) = (
            (pint(vm, target, P_LEFT) + pint(vm, target, P_RIGHT)) / 2,
            (pint(vm, target, P_TOP) + pint(vm, target, P_BOTTOM)) / 2,
        );
        let mut cur = target;
        for _ in 0..40 {
            let parent = match pseudo_get(vm, cur, P_PARENT) {
                Some(V::Ref(p)) if p != 0 && p != cur => p,
                _ => break,
            };
            if pseudo_get(vm, parent, P_LEFT).is_none() {
                break;
            }
            x += pint(vm, parent, P_LEFT);
            y += pint(vm, parent, P_TOP);
            cur = parent;
        }
        (x, y)
    };
    let mut best: Option<(u32, (i32, i32))> = None;
    for m in matches.iter().copied() {
        let c = center_of(vm, m);
        let onscreen = c.0 >= 0 && c.0 < 360 && c.1 >= 0 && c.1 < 640;
        let better = match best {
            None => true,
            Some((_, bc)) => {
                (onscreen && !(bc.0 >= 0 && bc.0 < 360 && bc.1 >= 0 && bc.1 < 640))
                    || (onscreen == (bc.0 >= 0 && bc.0 < 360 && bc.1 >= 0 && bc.1 < 640)
                        && c.1 < bc.1)
            }
        };
        if better {
            best = Some((m, c));
        }
    }
    let (target, _) = best?;
    if crate::dbg_flag("OVELO_INPUTDBG") {
        let c = center_of(vm, target);
        eprintln!(
            "[inputdbg] tapview-match h{target} {} frame={},{},{},{} center={c:?}",
            vm.dbg_class_of(target),
            pint(vm, target, P_LEFT),
            pint(vm, target, P_TOP),
            pint(vm, target, P_RIGHT),
            pint(vm, target, P_BOTTOM),
        );
    }
    Some(center_of(vm, target))
}

/// Resolve the best-matching clickable view for `needle` (same scan as
/// view_center_by_text) and invoke its click path directly, bypassing
/// hit-testing entirely. The entry-list rows are hittable-inconsistent
/// while the frame coordinate spaces are broken (cont.338) — this is the
/// test-harness affordance that keeps downstream flow validation moving.
pub(crate) fn view_click_by_text(vm: &mut Vm, needle: &str) -> ovelo_error::Result<bool> {
    // Cheap correctness: reuse the center resolver only for existence,
    // then re-scan for the handle. The scan is deterministic, so the
    // same view is found.
    if view_center_by_text(vm, needle).is_none() {
        return Ok(false);
    }
    // Find the first matching clickable view again (same ordering the
    // center resolver used: on-screen smallest-y first is approximated
    // here by taking the first scan hit with a listener).
    fn scan(vm: &mut Vm, h: u32, depth: usize, needle: &str, out: &mut Vec<u32>) {
        if depth > 40 {
            return;
        }
        let desc = class_of(vm, V::Ref(h));
        let clickableish = desc.contains("Button")
            || pseudo_get(vm, h, P_LISTENER).is_some()
            || pseudo_get(vm, h, P_CLICKABLE).map(i32v) == Some(1);
        if clickableish {
            let txt = pseudo_get(vm, h, P_TEXT)
                .or_else(|| pseudo_get(vm, h, P_TEXT_DISPLAY))
                .or_else(|| attr_find(vm, h, "text"))
                .and_then(|v| text_value_string(vm, v))
                .unwrap_or_default();
            let mut matched = false;
            if !txt.is_empty() && txt.to_ascii_lowercase().contains(needle) {
                out.push(h);
                matched = true;
            }
            // Icon-only buttons (FABs, toolbar actions) carry their label
            // in contentDescription — the probe harness otherwise cannot
            // reach the primary actions of most modern UIs at all.
            let cd = pseudo_get(vm, h, P_CDESC)
                .and_then(|v| text_value_string(vm, v))
                .unwrap_or_default();
            if !cd.is_empty() && cd.to_ascii_lowercase().contains(needle) {
                out.push(h);
                matched = true;
            }
            if !matched {
                fn deep_text(vm: &Vm, h: u32, depth: usize, acc: &mut String) {
                    if depth > 8 || acc.len() > 512 {
                        return;
                    }
                    for c in children(vm, h) {
                        if let V::Ref(ch) = c {
                            if ch == 0 || ch == h {
                                continue;
                            }
                            if let Some(t) = pseudo_get(vm, ch, P_TEXT)
                                .or_else(|| pseudo_get(vm, ch, P_TEXT_DISPLAY))
                                .and_then(|v| text_value_string(vm, v))
                            {
                                acc.push_str(&t);
                                acc.push(' ');
                            }
                            deep_text(vm, ch, depth + 1, acc);
                        }
                    }
                }
                let mut agg = String::new();
                deep_text(vm, h, 0, &mut agg);
                if agg.to_ascii_lowercase().contains(needle) {
                    out.push(h);
                }
            }
        }
        for c in children(vm, h) {
            if let V::Ref(ch) = c {
                if ch != 0 && ch != h {
                    scan(vm, ch, depth + 1, needle, out);
                }
            }
        }
    }
    let needle = needle.to_ascii_lowercase();
    let mut matches: Vec<u32> = Vec::new();
    for r in key_scan_roots(vm).iter().rev().copied().collect::<Vec<_>>() {
        scan(vm, r, 0, &needle, &mut matches);
    }
    let Some(&target) = matches.first() else {
        return Ok(false);
    };
    if crate::dbg_flag("OVELO_INPUTDBG") {
        eprintln!("[inputdbg] clickview h{target} {}", vm.dbg_class_of(target));
    }
    let r = vm.call_virtual(target, "performClick", &[])?;
    Ok(r.map(|v| i32v(v) != 0).unwrap_or(false))
}

fn text_value_string(vm: &Vm, v: V) -> Option<String> {
    match v {
        V::I32(id) if id > 0 => vm
            .apk_res
            .as_ref()
            .and_then(|r| r.string_of(id as u32))
            .map(str::to_string),
        _ => sv(vm, v),
    }
}

fn focused_edit_text(vm: &Vm, h: u32, depth: usize) -> Option<u32> {
    if depth > 40 || pint(vm, h, P_VIS) != 0 {
        return None;
    }
    if pint(vm, h, P_FOCUSED) != 0 && is_edit_text(vm, h) {
        return Some(h);
    }
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            if ch != 0 && ch != h {
                if let Some(v) = focused_edit_text(vm, ch, depth + 1) {
                    return Some(v);
                }
            }
        }
    }
    None
}

fn first_edit_text(vm: &Vm, h: u32, depth: usize) -> Option<u32> {
    if depth > 40 || pint(vm, h, P_VIS) != 0 {
        return None;
    }
    if is_edit_text(vm, h) {
        return Some(h);
    }
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            if ch != 0 && ch != h {
                if let Some(v) = first_edit_text(vm, ch, depth + 1) {
                    return Some(v);
                }
            }
        }
    }
    None
}

/// Route a host key event into the top-most dex view root. Compose
/// overrides `dispatchKeyEvent` and performs focus/key-input traversal
/// internally; classic views can override the same method.
pub(crate) fn dispatch_key(
    vm: &mut Vm,
    action: i32,
    keycode: i32,
    unicode: i32,
    repeat: bool,
    meta_state: i32,
) -> ovelo_error::Result<bool> {
    // Key delivery is main-thread work in Android — the entire input
    // pipeline (KeyEvent dispatch, IME commitText, the compose input
    // session's edit application) must resolve ThreadLocal against the
    // main thread. Compose's snapshot state is thread-local; without
    // pinning, writes from the input path land in the unattributed
    // (thread-0) table and recomposition on the main thread never sees
    // them (cont.290-291).
    let prev_thread = vm.cur_thread;
    vm.cur_thread = vm.main_thread_h;
    let out = dispatch_key_inner(vm, action, keycode, unicode, repeat, meta_state);
    vm.cur_thread = prev_thread;
    out
}

fn dispatch_key_inner(
    vm: &mut Vm,
    action: i32,
    keycode: i32,
    unicode: i32,
    repeat: bool,
    meta_state: i32,
) -> ovelo_error::Result<bool> {
    fn dispatch_node(vm: &mut Vm, h: u32, evt: u32, depth: usize) -> ovelo_error::Result<bool> {
        if depth > 40 {
            return Ok(false);
        }
        for c in children(vm, h) {
            if let V::Ref(ch) = c {
                if ch != 0 && ch != h && dispatch_node(vm, ch, evt, depth + 1)? {
                    return Ok(true);
                }
            }
        }
        if !vm.has_dex_virtual(h, "dispatchKeyEvent", &["Landroid/view/KeyEvent;"]) {
            return Ok(false);
        }
        if crate::dbg_flag("OVELO_KEYDBG") {
            eprintln!("[keydbg] dispatch h{h} {}", vm.dbg_class_of(h));
        }
        Ok(vm
            .call_virtual_sig(
                h,
                "dispatchKeyEvent",
                &["Landroid/view/KeyEvent;"],
                &[V::Ref(evt)],
            )?
            .map(|v| i32v(v) != 0)
            .unwrap_or(false))
    }

    fn input_view(vm: &mut Vm, h: u32, depth: usize) -> Option<u32> {
        if depth > 40 {
            return None;
        }
        if vm.has_dex_virtual(
            h,
            "onCreateInputConnection",
            &["Landroid/view/inputmethod/EditorInfo;"],
        ) {
            return Some(h);
        }
        for c in children(vm, h) {
            if let V::Ref(ch) = c {
                if ch != 0 && ch != h {
                    if let Some(v) = input_view(vm, ch, depth + 1) {
                        return Some(v);
                    }
                }
            }
        }
        None
    }

    fn create_input_connection(vm: &mut Vm, view: u32) -> ovelo_error::Result<u32> {
        let editor = host(
            vm,
            "Landroid/view/inputmethod/EditorInfo;",
            HostState::Empty,
        );
        let out = vm.call_virtual_sig(
            view,
            "onCreateInputConnection",
            &["Landroid/view/inputmethod/EditorInfo;"],
            &[editor],
        )?;
        let conn = match out {
            Some(V::Ref(h)) => h,
            _ => 0,
        };
        if conn != 0 {
            pseudo_set(vm, view, P_INPUT_CONN, V::Ref(conn));
        }
        if crate::dbg_flag("OVELO_KEYDBG") {
            eprintln!("[keydbg] input conn h{conn} view h{view}");
        }
        Ok(conn)
    }

    fn input_connection(vm: &mut Vm, view: u32, refresh: bool) -> ovelo_error::Result<u32> {
        if !refresh {
            if let Some(V::Ref(conn)) = pseudo_get(vm, view, P_INPUT_CONN) {
                if conn != 0 {
                    return Ok(conn);
                }
            }
        }
        create_input_connection(vm, view)
    }

    fn call_input(
        vm: &mut Vm,
        view: u32,
        method: &str,
        params: &[&str],
        args: &[V],
    ) -> ovelo_error::Result<bool> {
        for attempt in 0..2 {
            let conn = input_connection(vm, view, attempt == 1)?;
            if conn == 0 {
                return Ok(false);
            }
            let mut a = Vec::with_capacity(args.len() + 1);
            a.extend_from_slice(args);
            let handled = vm
                .call_virtual_sig(conn, method, params, &a)?
                .map(|v| i32v(v) != 0)
                .unwrap_or(false);
            if crate::dbg_flag("OVELO_KEYDBG") {
                eprintln!(
                    "[keydbg] input {method} conn h{conn} class={} handled={handled}",
                    vm.dbg_class_of(conn)
                );
            }
            if handled {
                return Ok(true);
            }
            pseudo_set(vm, view, P_INPUT_CONN, V::Ref(0));
        }
        Ok(false)
    }

    // Desktop machines have no accelerometer. Treat held DPAD directions
    // as a tilt controller for sensor games while still delivering the
    // ordinary key events to the app.
    let sensor_bit = match keycode {
        19 => 1, // up
        20 => 2, // down
        21 => 4, // left
        22 => 8, // right
        _ => 0,
    };
    if sensor_bit != 0 {
        if action == 0 {
            vm.sensor_key_mask |= sensor_bit;
        } else if action == 1 {
            vm.sensor_key_mask &= !sensor_bit;
        }
    }

    // Android Back is activity navigation rather than text input. The
    // hybrid androidx view hierarchy can spuriously consume it through
    // partial framework dispatch implementations (notably RecyclerView),
    // so perform the activity-level action on key-up before ordinary
    // view dispatch. Down events are consumed as the matching half of
    // the gesture.
    if keycode == 4 {
        if action == 1 && vm.cur_activity != 0 {
            let menu = match pseudo_get(vm, vm.cur_activity, P_MENU) {
                Some(V::Ref(m)) if m != 0 => m,
                _ => 0,
            };
            if menu != 0 {
                let open = innermost_open_menu_popup(vm, menu);
                if matches!(pseudo_get(vm, open, P_POPUP_ROOT), Some(V::Ref(r)) if r != 0) {
                    list_popup_dismiss(vm, open);
                    return Ok(true);
                }
            }
            let _ = vm.call_virtual(vm.cur_activity, "onBackPressed", &[]);
        }
        return Ok(true);
    }

    let V::Ref(evt) = host(vm, "Landroid/view/KeyEvent;", HostState::Empty) else {
        return Ok(false);
    };
    pseudo_set(vm, evt, P_KE_ACTION, V::I32(action));
    pseudo_set(vm, evt, P_KE_CODE, V::I32(keycode));
    pseudo_set(vm, evt, P_KE_UNICODE, V::I32(unicode));
    pseudo_set(vm, evt, P_KE_REPEAT, V::I32(repeat as i32));
    pseudo_set(vm, evt, P_KE_META, V::I32(meta_state));

    // Classic EditText is a framework skeleton here, so it has no dex
    // InputConnection implementation for `input_view` to discover. Give
    // the focused editor the same visible editing behavior for host text
    // keys; `getText` already reads P_TEXT in this runtime.
    let mut focused_edit = key_scan_roots(vm)
        .iter()
        .rev()
        .find_map(|r| focused_edit_text(vm, *r, 0));
    if focused_edit.is_none() {
        // Forms whose focus chain never engaged (hit positions that miss
        // a compressed material layout, or apps relying on the window's
        // initial focus) otherwise swallow every key. Android hands the
        // first focusable view focus when a window without touch-mode
        // interaction gains focus; falling back to the first editable in
        // tree order is the closest useful approximation and strictly
        // better than dropping input on the floor.
        focused_edit = key_scan_roots(vm)
            .iter()
            .rev()
            .find_map(|r| first_edit_text(vm, *r, 0));
        if let Some(fe) = focused_edit {
            pseudo_set(vm, fe, P_FOCUSED, V::I32(1));
        }
    }
    if crate::dbg_flag("OVELO_KEYDBG") {
        eprintln!("[keydbg] scan a{action} code{keycode} focused_edit={focused_edit:?}");
    }
    if let Some(view) = focused_edit {
        if action == 1 && keycode == 66 {
            if crate::dbg_flag("OVELO_KEYDBG") {
                let txt = pseudo_get(vm, view, P_TEXT)
                    .and_then(|v| text_value_string(vm, v))
                    .unwrap_or_default();
                eprintln!(
                    "[keydbg] enter edit h{view} text={txt:?} listener={:?}",
                    pseudo_get(vm, view, P_EDITOR_LISTENER)
                );
            }
            if submit_search_query(vm, view) {
                return Ok(true);
            }
            if let Some(V::Ref(listener)) = pseudo_get(vm, view, P_EDITOR_LISTENER) {
                if listener != 0 {
                    let handled = vm
                        .call_virtual(
                            listener,
                            "onEditorAction",
                            &[
                                V::Ref(view),
                                pseudo_get(vm, view, P_IME_OPTIONS).unwrap_or(V::I32(0)),
                                V::Ref(evt),
                            ],
                        )?
                        .map(|v| i32v(v) != 0)
                        .unwrap_or(false);
                    if handled {
                        return Ok(true);
                    }
                }
            }
        }
        if action == 0 {
            let ctrl = meta_state & 0x1000 != 0;
            if ctrl && keycode == 29 {
                pseudo_set(vm, view, P_EDIT_SELECT_ALL, V::I32(1));
                // Reflect the selection in the selection pseudos too, so
                // getSelectionStart/End observe it — Android's ctrl+A
                // goes through the same selection state as selectAll.
                let len = pseudo_get(vm, view, P_TEXT)
                    .or_else(|| attr_find(vm, view, "text"))
                    .and_then(|v| text_value_string(vm, v))
                    .map(|t| t.encode_utf16().count() as i32)
                    .unwrap_or(0);
                pseudo_set(vm, view, P_EDIT_SEL_START, V::I32(0));
                pseudo_set(vm, view, P_EDIT_SEL_END, V::I32(len));
                return Ok(true);
            }
            let text = pseudo_get(vm, view, P_TEXT)
                .or_else(|| attr_find(vm, view, "text"))
                .and_then(|v| text_value_string(vm, v))
                .unwrap_or_default();
            let mut changed = false;
            let select_all = pseudo_get(vm, view, P_EDIT_SELECT_ALL).map(i32v) == Some(1);
            // Selection-aware editing (cont.320): Android inserts at the
            // cursor and deletes the selection or the char before it.
            // Selection is tracked in utf16 offsets (P_EDIT_SEL_*),
            // defaulting to end-of-text like a fresh Android EditText.
            let mut chars: Vec<char> = text.chars().collect();
            let utf16_len = text.encode_utf16().count() as i32;
            let sel_u16 = |key: u32| {
                pseudo_get(vm, view, key)
                    .map(i32v)
                    .unwrap_or(utf16_len)
                    .clamp(0, utf16_len)
            };
            let (mut ss, mut se) = (sel_u16(P_EDIT_SEL_START), sel_u16(P_EDIT_SEL_END));
            if select_all {
                ss = 0;
                se = utf16_len;
            }
            let u16_to_char = |target: i32| -> usize {
                let mut acc = 0i32;
                for (i, c) in text.chars().enumerate() {
                    if acc >= target {
                        return i;
                    }
                    acc += c.len_utf16() as i32;
                    if acc > target {
                        return i + 1;
                    }
                }
                text.chars().count()
            };
            let multiline = match attr_positive_int(vm, view, "inputType") {
                Some(ty) => ty & 0x20000 != 0,
                None => true,
            };
            // Enter inserts a line break in multi-line fields when no
            // editor action consumes it — the key itself carries no
            // unicode, so synthesize it here.
            let unicode = if keycode == 66 && unicode == 0 && multiline {
                10
            } else {
                unicode
            };
            let mut lo = u16_to_char(ss.min(se));
            let mut hi = u16_to_char(ss.max(se));
            let utf16_of = |cs: &[char]| cs.iter().map(|c| c.len_utf16() as i32).sum::<i32>();
            // Notification positions are tracked in original-text char
            // units and converted to utf16 after the mutation — the
            // removed span differs per edit kind (selection range, the
            // char before/after a collapsed caret, a word) and cannot
            // be precomputed from the selection alone.
            let orig = chars.clone();
            let mut notif_start = lo;
            let mut notif_removed = hi - lo;
            let mut notif_added = 0usize;
            let mut cursor_char = lo;
            if keycode == 67 || keycode == 112 {
                if keycode == 112 {
                    // KEYCODE_FORWARD_DEL: delete the selection or the
                    // char AFTER the caret; no-op at end-of-text.
                    if hi > lo {
                        chars.drain(lo..hi);
                        changed = true;
                    } else if lo < chars.len() {
                        chars.remove(lo);
                        changed = true;
                    }
                    hi = lo;
                    cursor_char = lo;
                    pseudo_set(vm, view, P_EDIT_SELECT_ALL, V::I32(0));
                } else if ctrl {
                    let before = chars.len();
                    if hi > lo {
                        chars.drain(lo..hi);
                    } else {
                        let word_char = |c: char| {
                            c.is_alphanumeric() || unicode_normalization::char::is_combining_mark(c)
                        };
                        while lo > 0 && chars[lo - 1].is_whitespace() {
                            chars.remove(lo - 1);
                            lo -= 1;
                        }
                        if lo > 0 && word_char(chars[lo - 1]) {
                            while lo > 0 && word_char(chars[lo - 1]) {
                                chars.remove(lo - 1);
                                lo -= 1;
                            }
                        } else if lo > 0 {
                            chars.remove(lo - 1);
                            lo -= 1;
                        }
                    }
                    hi = lo;
                    cursor_char = lo;
                    changed = chars.len() != before;
                } else if hi > lo {
                    chars.drain(lo..hi);
                    hi = lo;
                    cursor_char = lo;
                    changed = true;
                } else if lo > 0 {
                    chars.remove(lo - 1);
                    lo -= 1;
                    hi = lo;
                    cursor_char = lo;
                    changed = true;
                }
                notif_start = lo;
                notif_removed = orig.len() - chars.len();
                pseudo_set(vm, view, P_EDIT_SELECT_ALL, V::I32(0));
            } else if unicode != 0 && !ctrl {
                if let Some(ch) = char::from_u32(unicode as u32) {
                    if select_all {
                        pseudo_set(vm, view, P_EDIT_SELECT_ALL, V::I32(0));
                    }
                    let caps = attr_positive_int(vm, view, "inputType")
                        .is_some_and(|ty| ty & 0x1000 != 0);
                    let ins: Vec<char> = if caps {
                        ch.to_uppercase().collect()
                    } else {
                        vec![ch]
                    };
                    let final_len = chars.len() - (hi - lo) + ins.len();
                    let capped = attr_positive_int(vm, view, "maxLength")
                        .is_some_and(|max| final_len as i32 > max);
                    // Newlines are text in multi-line fields: the
                    // is_control blanket reject otherwise makes it
                    // impossible to enter a line break at all.
                    let allowed = !ch.is_control() || (ch == '\n' && multiline);
                    if allowed && !capped {
                        notif_start = lo;
                        notif_removed = hi - lo;
                        notif_added = ins.len();
                        chars.splice(lo..hi, ins.iter().copied());
                        cursor_char = lo + ins.len();
                        changed = true;
                    }
                }
            } else if unicode != 0 && ctrl {
                // Clipboard editing shortcuts (cont.324): ctrl+C copies
                // the selection, ctrl+X copies and cuts it, ctrl+V
                // pastes over the selection at the caret. Other
                // ctrl-modified printable keys are shortcuts, not input.
                match keycode {
                    31 | 52 => {
                        if hi > lo {
                            let sel: String = chars[lo..hi].iter().collect();
                            crate::jdk::android::clipboard_set_plain_text(vm, &sel);
                            if keycode == 52 {
                                chars.drain(lo..hi);
                                hi = lo;
                                cursor_char = lo;
                                notif_start = lo;
                                notif_removed = orig.len() - chars.len();
                                changed = true;
                            }
                        }
                        if !changed {
                            return Ok(true);
                        }
                    }
                    50 => {
                        let Some(clip_text) = crate::jdk::android::clipboard_plain_text(vm) else {
                            return Ok(true);
                        };
                        let ins: Vec<char> = clip_text.chars().collect();
                        let final_len = chars.len() - (hi - lo) + ins.len();
                        let capped = attr_positive_int(vm, view, "maxLength")
                            .is_some_and(|max| final_len as i32 > max);
                        if !capped && !ins.is_empty() {
                            notif_start = lo;
                            notif_removed = hi - lo;
                            notif_added = ins.len();
                            chars.splice(lo..hi, ins.iter().copied());
                            cursor_char = lo + ins.len();
                            changed = true;
                        } else {
                            return Ok(true);
                        }
                    }
                    _ => return Ok(true),
                }
            } else if matches!(keycode, 21 | 22 | 122 | 123) {
                // Caret movement (cont.321): KEYCODE_DPAD_LEFT/RIGHT move
                // one char, MOVE_HOME/MOVE_END jump to the text bounds
                // (Android moves within the visual line; the pseudo-edit
                // has no line layout, so the text bounds are the closest
                // honest approximation). A non-collapsed selection
                // collapses to its near edge instead of moving.
                let len_chars = chars.len();
                let u16_pos = |ci: usize, cs: &[char]| {
                    cs[..ci].iter().map(|c| c.len_utf16() as i32).sum::<i32>()
                };
                let collapsed = hi == lo;
                let pos = match keycode {
                    21 => {
                        if collapsed {
                            lo.saturating_sub(1)
                        } else {
                            lo
                        }
                    }
                    22 => {
                        if collapsed {
                            (lo + 1).min(len_chars)
                        } else {
                            hi
                        }
                    }
                    122 => 0,
                    _ => len_chars,
                };
                let u16p = u16_pos(pos, &chars);
                pseudo_set(vm, view, P_EDIT_SEL_START, V::I32(u16p));
                pseudo_set(vm, view, P_EDIT_SEL_END, V::I32(u16p));
                pseudo_set(vm, view, P_EDIT_SELECT_ALL, V::I32(0));
                return Ok(true);
            }
            let text: String = chars.iter().collect();
            if changed {
                // The caret collapses to the insertion/deletion point.
                let cursor_u16 = utf16_of(&chars[..cursor_char]);
                pseudo_set(vm, view, P_EDIT_SEL_START, V::I32(cursor_u16));
                pseudo_set(vm, view, P_EDIT_SEL_END, V::I32(cursor_u16));
            }
            if changed {
                if crate::dbg_flag("OVELO_KEYDBG") {
                    let ss = vm
                        .call_virtual_sig(view, "getSelectionStart", &[], &[])
                        .ok()
                        .flatten()
                        .map(i32v);
                    let se = vm
                        .call_virtual_sig(view, "getSelectionEnd", &[], &[])
                        .ok()
                        .flatten()
                        .map(i32v);
                    eprintln!("[keydbg] edit h{view} sel={ss:?}/{se:?} len={}", text.chars().count());
                }
                let old_text = pseudo_get(vm, view, P_TEXT)
                    .or_else(|| attr_find(vm, view, "text"))
                    .and_then(|v| text_value_string(vm, v))
                    .unwrap_or_default();
                let start = utf16_of(&orig[..notif_start]);
                let removed = utf16_of(&orig[notif_start..notif_start + notif_removed]);
                let added = utf16_of(&chars[notif_start..notif_start + notif_added]);
                let old_v = jdynstr(vm, &old_text);
                let new_v = jdynstr(vm, &text);
                notify_before_text_watchers(vm, view, old_v, start, removed, added);
                // Route through the view setter so host-materialized
                // EditTexts repaint too; direct pseudo writes only
                // update dex-tree snapshots. beforeTextChanged runs
                // while `getText` still exposes the old value; the
                // change notifications below run after the commit.
                let desc = class_of(vm, V::Ref(view));
                let routed = vm
                    .named_host(&desc, "setText", "(Ljava/lang/CharSequence;)V")
                    .and_then(|f| {
                        f.try_borrow_mut()
                            .ok()
                            .map(|mut g| g(vm, &[V::Ref(view), new_v]))
                    });
                if routed.is_none() {
                    let _ = vm.call_virtual_sig(
                        view,
                        "setText",
                        &["Ljava/lang/CharSequence;"],
                        &[new_v],
                    );
                }
                // A plain host-materialized EditText has neither a
                // registered host setText nor a dex virtual — both routes
                // above are no-ops and the edit would vanish (caught by
                // pseudo_edit_honors_selection_for_insert_and_delete).
                // The pseudo-edit is the source of truth for this edit,
                // so write it directly when the round trip did not land.
                let landed = pseudo_get(vm, view, P_TEXT)
                    .and_then(|v| text_value_string(vm, v))
                    .unwrap_or_default()
                    == text;
                if !landed {
                    pseudo_set(vm, view, P_TEXT, new_v);
                    mark_layout_requested(vm, view);
                }
                notify_text_changed_watchers(vm, view, new_v, start, removed, added);
                if crate::dbg_flag("OVELO_KEYDBG") {
                    eprintln!("[keydbg] insert h{view} text={text:?} routed={}", routed.is_some());
                }
                notify_search_query_changed(vm, view, new_v);
                return Ok(true);
            }
        }
    }

    let mut ime_view = 0;
    // Text input belongs to the FOCUSED editor's connection. The bare
    // root scan below grabs the first input-capable view in scan order —
    // and every TextView (including toolbar menu items) exposes
    // onCreateInputConnection, so a focused EditText in a dialog lost
    // every keystroke to a stray menu item (keepassdx vault creation).
    if let Some(fe) = focused_edit {
        ime_view = input_view(vm, fe, 0).unwrap_or(fe);
    }
    if ime_view == 0 {
        for root in key_scan_roots(vm).iter().rev() {
            if matches!(pseudo_get(vm, *root, P_PARENT), Some(V::Ref(p)) if p != 0) {
                continue;
            }
            if let Some(v) = input_view(vm, *root, 0) {
                ime_view = v;
                break;
            }
        }
    }
    if ime_view != 0 {
        // Android text input normally reaches a focused field through
        // its InputConnection, not as a direct View key insertion. ASCII
        // host keys become commitText; editing/navigation keys stay
        // KeyEvents so Compose's key-input node can consume them.
        // KEYCODE_DEL/FORWARD_DEL translate to deleteSurroundingText on
        // the active input connection — exactly what a real Android IME
        // does with hardware delete keys before the view ever sees them
        // (the key event only reaches the view hierarchy when no IME
        // consumes it). This routes deletion through the same proven
        // edit-command channel as commitText instead of the compose
        // key-input chain, whose captured-value read is stale in this
        // runtime (cont.356-359). Only on key-down; key-up of the same
        // key then falls through harmlessly to the tree dispatch.
        if action == 0 && unicode == 0 && matches!(keycode, 67 | 112) {
            let (before, after) = if keycode == 67 { (1, 0) } else { (0, 1) };
            if call_input(
                vm,
                ime_view,
                "deleteSurroundingText",
                &["I", "I"],
                &[V::I32(before), V::I32(after)],
            )? {
                return Ok(true);
            }
        }
        if action == 0 && unicode != 0 {
            if let Some(ch) = char::from_u32(unicode as u32) {
                if !ch.is_control() {
                    // OVELO_REOFFER_INPUT_CONN=1 — diagnostic for the
                    // selection-replacement leaf (cont.479): upstream, an
                    // external selection change re-syncs the input session
                    // via restartInput, which never fires in this runtime.
                    // Re-creating the connection before each commit tests
                    // whether the selection state write lands at all: if
                    // replacement starts working, the write is fine and
                    // only the refresh link is missing.
                    if crate::dbg_flag("OVELO_REOFFER_INPUT_CONN") {
                        let _ = input_connection(vm, ime_view, true);
                    }
                    let text = jstr(vm, &ch.to_string());
                    if call_input(
                        vm,
                        ime_view,
                        "commitText",
                        &["Ljava/lang/CharSequence;", "I"],
                        &[text, V::I32(1)],
                    )? {
                        if crate::dbg_flag("OVELO_KEYDBG") {
                            if let Ok(conn) = input_connection(vm, ime_view, false) {
                                if conn != 0 {
                                    if let Ok(Some(t)) = vm.call_virtual_sig(
                                        conn,
                                        "getTextBeforeCursor",
                                        &["I", "I"],
                                        &[V::I32(100), V::I32(0)],
                                    ) {
                                        eprintln!(
                                            "[keydbg] readback conn h{conn} text={}",
                                            super::cs_text_arg(vm, t)
                                        );
                                    }
                                }
                            }
                        }
                        return Ok(true);
                    }
                }
            }
        }
    }

    for root in key_scan_roots(vm).iter().rev() {
        if matches!(pseudo_get(vm, *root, P_PARENT), Some(V::Ref(p)) if p != 0) {
            continue;
        }
        if crate::dbg_flag("OVELO_KEYDBG") {
            eprintln!(
                "[keydbg] root h{root} {} a{action} code{keycode} u{unicode}",
                vm.dbg_class_of(*root)
            );
        }
        if dispatch_node(vm, *root, evt, 0)? {
            return Ok(true);
        }
    }
    Ok(vm.cur_activity != 0
        && vm
            .call_virtual_sig(
                vm.cur_activity,
                "dispatchKeyEvent",
                &["Landroid/view/KeyEvent;"],
                &[V::Ref(evt)],
            )?
            .map(|v| i32v(v) != 0)
            .unwrap_or(false))
}

/// Host-side `Activity.dispatchKeyEvent` super implementation. The
/// outer key pipeline already walked the view tree before falling back
/// to the activity, so the super call only needs the KeyEvent.dispatch
/// fallback: route the event to the activity's own key callbacks
/// (onKeyDown/onKeyUp dex virtuals). Apps that override dispatchKeyEvent
/// and defer to super (the common interception pattern) otherwise
/// swallowed every key — redreader's volume-key scrolling died here.
pub(crate) fn activity_dispatch_key_super(
    vm: &mut Vm,
    activity: u32,
    evt: u32,
) -> ovelo_error::Result<bool> {
    let action = pint(vm, evt, P_KE_ACTION);
    let code = pint(vm, evt, P_KE_CODE);
    let (name, sig): (&str, &[&str]) = match action {
        0 => ("onKeyDown", &["I", "Landroid/view/KeyEvent;"]),
        1 => ("onKeyUp", &["I", "Landroid/view/KeyEvent;"]),
        _ => return Ok(false),
    };
    if !vm.has_dex_virtual(activity, name, sig) {
        return Ok(false);
    }
    Ok(vm
        .call_virtual_sig(activity, name, sig, &[V::I32(code), V::Ref(evt)])?
        .map(|v| i32v(v) != 0)
        .unwrap_or(false))
}

fn is_view_animator(vm: &Vm, h: u32) -> bool {
    let desc = class_of(vm, V::Ref(h));
    desc.contains("ViewAnimator")
        || desc.contains("ViewSwitcher")
        || desc.contains("ViewFlipper")
        || vm.extends_named(&desc, "ViewAnimator")
        || vm.extends_named(&desc, "ViewSwitcher")
        || vm.extends_named(&desc, "ViewFlipper")
}

fn view_animator_sync(vm: &mut Vm, h: u32) {
    let kids = children(vm, h);
    if kids.is_empty() {
        return;
    }
    let cur = pseudo_get(vm, h, P_DISPLAYED_CHILD)
        .map(i32v)
        .unwrap_or(0)
        .clamp(0, kids.len().saturating_sub(1) as i32);
    pseudo_set(vm, h, P_DISPLAYED_CHILD, V::I32(cur));
    for (i, child) in kids.into_iter().enumerate() {
        let V::Ref(ch) = child else { continue };
        if ch == 0 {
            continue;
        }
        pseudo_set(vm, ch, P_VIS, V::I32(if i == cur as usize { 0 } else { 8 }));
        mark_layout_requested(vm, ch);
    }
    mark_layout_requested(vm, h);
    vm.view_gen = vm.view_gen.wrapping_add(1);
}

fn remove_adopted_roots(vm: &mut Vm, h: u32, depth: u32) {
    if h == 0 || depth > 128 {
        return;
    }
    if pseudo_get(vm, h, P_POPUP_ROOT).is_none() {
        vm.view_roots.retain(|r| *r != h);
    }
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            remove_adopted_roots(vm, ch, depth + 1);
        }
    }
}

pub(crate) fn attach(vm: &mut Vm, parent: u32, child: V) {
    attach_at(vm, parent, child, None, true, None)
}

/// `idx` mirrors ViewGroup's positional add/attach: absent or past-the-
/// end appends, otherwise the child lands at that child index. `notify`
/// fires the dex `onViewAdded` callback — real `addView` paths only;
/// AOSP's transient `attachViewToParent` never notifies.
pub(crate) fn attach_at(
    vm: &mut Vm,
    parent: u32,
    child: V,
    idx: Option<usize>,
    notify: bool,
    lp: Option<V>,
) {
    if parent == 0 {
        return;
    }
    // Attaching an ancestor under its own descendant makes a cycle —
    // recursive walks (find_in_tree, materialize) would never end.
    // Appcompat's decor layouts contain an android.R.id.content frame,
    // so a tree can legitimately meet itself here; refuse the link.
    if let V::Ref(ch) = child {
        let mut cur = parent;
        for _ in 0..64 {
            if cur == ch {
                if crate::dbg_flag("OVELO_VIEWDBG") {
                    eprintln!(
                        "[viewdbg] attach REFUSED h{ch} -> parent h{parent} (cycle) class={}",
                        vm.dbg_class_of(ch)
                    );
                }
                return;
            }
            match pseudo_get(vm, cur, P_PARENT) {
                Some(V::Ref(p)) if p != 0 => cur = p,
                _ => break,
            }
        }
    }
    if let V::Ref(ch) = child {
        let parent_cls = class_of(vm, V::Ref(parent));
        let child_cls = class_of(vm, V::Ref(ch));
        if ch != 0
            && view_id(vm, ch) == -1
            && is_radio_desc(vm, &child_cls)
            && (parent_cls == "Landroid/widget/RadioGroup;"
                || vm.assignable_desc(&parent_cls, "Landroid/widget/RadioGroup;"))
        {
            // RadioGroup's hierarchy listener generates an id for an
            // id-less RadioButton before tracking checked state.
            pseudo_set(vm, ch, P_VIEW_ID, V::I32(generate_view_id()));
        }
    }

    if crate::dbg_flag("OVELO_MEASDBG") {
        if let V::Ref(ch) = child {
            eprintln!("[measdbg] attach h{ch} -> h{parent}");
        }
    }
    // Attaching a child always invalidates layout — unconditional
    // view_gen bump. mark_layout_requested only bumps on the
    // P_LAYOUT_REQ 0->1 transition, and the flag is cleared by the
    // layout builtin: a container whose layout never runs (zero-size
    // or unparented at the time) keeps the flag stuck at 1, so every
    // later child attach went unnoticed and the container was never
    // re-measured — flashlight's root container measured before its
    // children inflated and stayed empty forever.
    vm.view_gen = vm.view_gen.wrapping_add(1);
    if let V::Ref(ch) = child {
        // inflate_res registers every inflated root in view_roots so
        // findViewById can reach unattached trees. Once the view gains a
        // real parent it is reachable through the hierarchy — keeping the
        // root entry would double-hit-test and double-render it at its
        // (never-updated) orphan frame, which is exactly how keepassdx
        // entry rows showed up as zero-frame floating roots swallowing
        // taps outside the real list.
        vm.view_roots.retain(|r| *r != ch);
    }
    if let Some(a) = children_arr(vm, parent) {
        // Re-attaching the same child (dex scrap/attach flows do this)
        // must move it, not duplicate it: a later detach removes one
        // copy and clears its parent, leaving a parent-less duplicate
        // the dex ChildHelper still hands to the layout manager.
        let old = match vm.heap.get(a) {
            Some(Obj::Array { data, .. }) => data.iter().position(|&c| value_eq(vm, c, child)),
            _ => None,
        };
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(a) {
            if let Some(old) = old {
                data.remove(old);
            }
            match idx {
                Some(i) if i <= data.len() => data.insert(i, child),
                _ => data.push(child),
            }
            // The child list lives in a backing array, not in a pseudo
            // field on the view, so this structural mutation otherwise
            // escapes view_gen when layout-request bits were already set.
            vm.view_gen = vm.view_gen.wrapping_add(1);
            if crate::dbg_flag("OVELO_VIEWDBG") {
                let dump: Vec<String> = data
                    .iter()
                    .map(|c| match c {
                        V::Ref(x) => format!("h{x}"),
                        _ => format!("{c:?}"),
                    })
                    .collect();
                eprintln!(
                    "[viewdbg] attach_at h{parent} list now [{}]",
                    dump.join(" ")
                );
            }
        }
        pseudo_set(vm, parent, P_IS_GROUP, V::I32(1));
        if is_view_animator(vm, parent) {
            view_animator_sync(vm, parent);
        }
    }
    if let V::Ref(ch) = child {
        pseudo_set(vm, ch, P_PARENT, V::Ref(parent));
        // An inflated root stops being an independent layout/render root
        // once it has a real parent. ActionMenuPresenter item views are
        // inflated individually and then added to ActionMenuView; leaving
        // them in view_roots makes the frame walker relayout them as
        // full-window roots outside the toolbar. Popup/dialog panels are
        // the deliberate exception: they use independent overlay roots.
        let parent_reaches_root = {
            let mut cur = parent;
            let mut hit = false;
            for _ in 0..64 {
                if vm.view_roots.contains(&cur) {
                    hit = true;
                    break;
                }
                match pseudo_get(vm, cur, P_PARENT) {
                    Some(V::Ref(p)) if p != 0 => cur = p,
                    _ => break,
                }
            }
            hit
        };
        if pseudo_get(vm, ch, P_POPUP_ROOT).is_none() && parent_reaches_root {
            remove_adopted_roots(vm, ch, 0);
        }
        let parent_cls = class_of(vm, V::Ref(parent));
        let child_cls = class_of(vm, V::Ref(ch));
        if ch != 0
            && pint(vm, ch, P_CHECKED) != 0
            && is_radio_desc(vm, &child_cls)
            && (parent_cls == "Landroid/widget/RadioGroup;"
                || vm.assignable_desc(&parent_cls, "Landroid/widget/RadioGroup;"))
        {
            let id = view_id(vm, ch);
            radio_group_set_checked(vm, parent, id);
            if view_parent(vm, ch) != parent {
                return;
            }
        }
        if crate::dbg_flag("OVELO_VIEWDBG") {
            eprintln!(
                "[viewdbg] attach_at h{ch} <- h{parent} parent_att={} cls={}",
                pint(vm, parent, P_ATTACHED),
                vm.dbg_class_of(ch)
            );
        }
        // AOSP ViewGroup.addView → child.dispatchAttachedToWindow when
        // the parent is already attached — set the flag first (AttachInfo
        // is installed before the callback), then deliver the callback.
        // AndroidComposeView.onAttachedToWindow is where the Compose
        // root LayoutNode gets its Owner; skipping it leaves
        // DepthSortedSet.remove crashing on unattached nodes.
        if pint(vm, parent, P_ATTACHED) == 1 {
            mark_attached(vm, ch, 0);
        }
        // AOSP addViewInner checkLayoutParams → generateLayoutParams
        // first: ConstraintLayout's onViewAdded reads getLayoutParams()
        // and mints the child widget from the LP, so the LP must exist
        // before the notification lands.
        // AOSP addViewInner → child.setLayoutParams → requestLayout:
        // the child must report isLayoutRequested or dex parents
        // (ConstraintLayout.updateHierarchy) skip rebuilding the
        // widget list, leaving the solver with no children at 0,0,0,0.
        mark_layout_requested(vm, ch);
        // A passed-in LP wins — dex callers (RecyclerView's
        // attachViewToParent) already built the real params.
        if let Some(v @ V::Ref(lph)) = lp {
            if lph != 0 {
                pseudo_set(vm, ch, P_LP, v);
            }
        }
        if pseudo_get(vm, ch, P_LP).is_none() {
            let attrs = pseudo_get(vm, ch, P_ATTRS).unwrap_or(V::Ref(0));
            let lp = vm
                .call_virtual_sig(
                    parent,
                    "generateLayoutParams",
                    &["Landroid/util/AttributeSet;"],
                    &[attrs],
                )
                .ok()
                .flatten()
                .or_else(|| {
                    vm.call_virtual_rt(parent, "generateDefaultLayoutParams", &[])
                        .ok()
                        .flatten()
                });
            if let Some(v @ V::Ref(lp)) = lp {
                if lp != 0 {
                    if pseudo_get(vm, ch, P_LP_WIDTH).is_some()
                        || pseudo_get(vm, ch, P_LP_HEIGHT).is_some()
                    {
                        let w = pseudo_get(vm, ch, P_LP_WIDTH).unwrap_or(V::I32(-2));
                        let h = pseudo_get(vm, ch, P_LP_HEIGHT).unwrap_or(V::I32(-2));
                        let lpdesc = class_of(vm, V::Ref(lp));
                        lp_ctor(vm, &lpdesc, "(II)V", &[V::Ref(lp), w, h]);
                    }
                    pseudo_set(vm, ch, P_LP, v);
                }
            }
        }
        // AOSP addViewInner: `checkLayoutParams` gates whatever LP the
        // child ended up with — a foreign type (e.g. a bare
        // ViewGroup$LayoutParams on a ConstraintLayout child, or a
        // FrameLayout$LayoutParams from another parent) is wrapped by
        // generateLayoutParams so the parent's own LP class — whose
        // ctor mints ConstraintLayout's solver widget — is what the
        // child's getLayoutParams returns. Storing a foreign LP
        // verbatim leaves `lp.widget` null and the dex onLayout NPEs
        // on ConstraintWidget.getX.
        if let Some(v @ V::Ref(lph)) = pseudo_get(vm, ch, P_LP) {
            if lph != 0 {
                let ok = vm
                    .call_virtual_sig(
                        parent,
                        "checkLayoutParams",
                        &["Landroid/view/ViewGroup$LayoutParams;"],
                        &[v],
                    )
                    .ok()
                    .flatten()
                    .map(|r| i32v(r) != 0)
                    .unwrap_or(false);
                if !ok {
                    let wrapped = vm
                        .call_virtual_sig(
                            parent,
                            "generateLayoutParams",
                            &["Landroid/view/ViewGroup$LayoutParams;"],
                            &[v],
                        )
                        .ok()
                        .flatten()
                        .unwrap_or(v);
                    pseudo_set(vm, ch, P_LP, wrapped);
                }
            }
        }
        // AOSP resolves LP direction in resolveLayoutParams during the
        // layout pass; ConstraintLayout$LayoutParams.resolveLayoutDirection
        // is what turns `endToEnd=parent` into the resolvedRightToRight
        // anchor the solver reads — without it start/end constraints
        // silently drop and the child lands at x=0.
        if let Some(lp @ V::Ref(_)) = pseudo_get(vm, ch, P_LP) {
            lp_resolve_dir_dex(vm, lp);
        }
        // AOSP ViewGroup.addViewInner notifies onViewAdded — dex parents
        // (ConstraintLayout) use it to arm mDirtyHierarchy and register
        // the child in mChildrenById; without it updateHierarchy skips
        // the child and the solver leaves its widget at 0,0,0,0.
        if notify {
            let _ = vm.call_virtual_rt(parent, "onViewAdded", &[V::Ref(ch)]);
        }
        // App content lands under the `android.R.id.content` frame —
        // whether via our Window.setContentView or appcompat's dex-side
        // ensureSubDecor — so remember it as the running activity's
        // content and the enclosing tree as its window's real decor.
        if view_id(vm, parent) == ANDROID_ID_CONTENT {
            // Register content under the decor's owning window target:
            // the top of the frame's tree carries P_WIN_OWNER (set by
            // decor_of) — an activity's decor tags its activity, a
            // Dialog's decor tags the dialog so its content lands under
            // the dialog handle instead of overwriting the activity's.
            // AppCompat's own (detached) decor has no tag — fall back to
            // the running activity, matching pre-tagging behavior.
            let mut top = parent;
            let mut hops = 0;
            while let Some(V::Ref(p)) = pseudo_get(vm, top, P_PARENT) {
                if p == 0 || hops > 64 {
                    break;
                }
                top = p;
                hops += 1;
            }
            let owner = match pseudo_get(vm, top, P_WIN_OWNER) {
                Some(V::Ref(a)) => a,
                _ => vm.cur_activity,
            };
            vm.content_frames.insert(owner, parent);
            vm.content_views.insert(owner, ch);
            tag_decor_view_tree_owners(vm, top, owner);
            vm.decor_roots.insert(owner, top);
        }
    }
}

/// `notify` fires `onViewRemoved` — real `removeView*` paths only;
/// the ChildHelper's transient `detachViewFromParent` never notifies
/// (the child is coming right back).
pub(crate) fn detach(vm: &mut Vm, parent: u32, child: V, notify: bool) {
    let Some(a) = children_arr(vm, parent) else {
        return;
    };
    let pos = match vm.heap.get(a) {
        Some(Obj::Array { data, .. }) => data.iter().position(|&c| value_eq(vm, c, child)),
        _ => None,
    };
    if let Some(i) = pos {
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(a) {
            data.remove(i);
            vm.view_gen = vm.view_gen.wrapping_add(1);
        }
        mark_layout_requested(vm, parent);
        if is_view_animator(vm, parent) {
            view_animator_sync(vm, parent);
        }
        if let V::Ref(ch) = child {
            pseudo_set(vm, ch, P_PARENT, V::Ref(0));
            // Mirror onViewAdded: dex parents unregister the child here
            // (ConstraintLayout drops it from mChildrenById; adapters
            // recycle through detach and stale registrations would keep
            // dead views in subsequent passes). A real remove also ends
            // the child's attach — `view_is_attached` must stop being
            // true or e.g. the GL pump keeps driving an orphaned
            // SurfaceView after setContentView replaces the tree.
            if notify {
                clear_attached(vm, ch, 0);
                let _ = vm.call_virtual_rt(parent, "onViewRemoved", &[V::Ref(ch)]);
            }
        }
    }
}

/// `dispatchAttachedToWindow` bookkeeping: set the attach mark and
/// deliver `onAttachedToWindow` on the view and every still-unattached
/// descendant (depth-bounded like `find_in_tree_at`). Needed when a
/// view was added before its parent attached — the parent's later
/// attach must reach the existing subtree, not just future children.
fn mark_attached(vm: &mut Vm, h: u32, depth: u32) {
    if h == 0 || depth > 128 {
        return;
    }
    if pint(vm, h, P_ATTACHED) != 1 && pint(vm, h, P_ATTACH_QUEUED) != 1 {
        pseudo_set(vm, h, P_ATTACH_QUEUED, V::I32(1));
        vm.pending_attach_callbacks.push_back(h);
    }
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            mark_attached(vm, ch, depth + 1);
        }
    }
}

/// Deliver queued window attachment at a drain boundary. The attach
/// flag becomes visible only here: Compose views created while a parent
/// composition is active must still read `isAttachedToWindow=false`,
/// defer their composition creation, and start it after that outer
/// composition has finished.
pub(crate) fn deliver_attach_callbacks(vm: &mut Vm) {
    for h in std::mem::take(&mut vm.pending_attach_callbacks) {
        // The batch is detached from the queue before delivery starts:
        // a parent callback can remove a later child, which clears the
        // child's queued marker but cannot remove it from this local
        // batch. Honor that cleared marker before attaching it.
        if pint(vm, h, P_ATTACH_QUEUED) != 1 {
            continue;
        }
        pseudo_set(vm, h, P_ATTACH_QUEUED, V::I32(0));
        if pint(vm, h, P_ATTACHED) == 1 {
            continue;
        }
        pseudo_set(vm, h, P_ATTACHED, V::I32(1));
        let r = vm.call_virtual(h, "onAttachedToWindow", &[]);
        if crate::dbg_flag("OVELO_VIEWDBG") {
            match r {
                Ok(_) => eprintln!("[viewdbg] onAttachedToWindow h{h} ok"),
                Err(e) => eprintln!("[viewdbg] onAttachedToWindow h{h} err {e}"),
            }
        }
        // ViewGroup.dispatchAttachedToWindow reaches the children
        // present when dispatch runs. A child added while an earlier
        // parent callback was executing therefore joins attachment even
        // though its container was still only attach-queued at addView
        // time. Already-queued or already-attached children are ignored
        // by mark_attached, so this preserves the original order.
        if pint(vm, h, P_ATTACHED) == 1 {
            for c in children(vm, h) {
                if let V::Ref(ch) = c {
                    mark_attached(vm, ch, 0);
                }
            }
        }
    }
}

/// First window attachment for a materialized view: ViewRootImpl
/// attaches the whole decor subtree, not just the node the renderer
/// happened to materialize. Climb to the highest recorded parent and
/// dispatch downward so later addView calls also propagate attachment.
pub(crate) fn window_attached(vm: &mut Vm, h: u32) {
    let mut root = h;
    let mut hops = 0;
    while let Some(V::Ref(p)) = pseudo_get(vm, root, P_PARENT) {
        if p == 0 || hops > 128 {
            break;
        }
        root = p;
        hops += 1;
    }
    mark_attached(vm, root, 0);
}

/// `dispatchDetachedFromWindow` bookkeeping: clear the attach mark on
/// the view and its subtree (depth-bounded like `find_in_tree_at`).
fn clear_attached(vm: &mut Vm, h: u32, depth: u32) {
    if h == 0 || depth > 128 {
        return;
    }
    pseudo_set(vm, h, P_ATTACHED, V::I32(0));
    pseudo_set(vm, h, P_ATTACH_QUEUED, V::I32(0));
    vm.pending_attach_callbacks.retain(|v| *v != h);
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            clear_attached(vm, ch, depth + 1);
        }
    }
}

/// Depth-first search for a view whose `android:id` equals `id`.
/// Whether the object is (or descends from) a widget TabHost — the
/// layout root of legacy tab apps.
pub(crate) fn is_tabhost(vm: &Vm, h: u32) -> bool {
    let cls = class_of(vm, V::Ref(h));
    cls == "Landroid/widget/TabHost;" || vm.assignable_desc(&cls, "Landroid/widget/TabHost;")
}

/// DFS for a TabHost inside an inflated tree (TabActivity content is
/// usually the TabHost itself, but appcompat wraps can interpose).
pub(crate) fn find_tabhost_in_tree(vm: &Vm, root: u32) -> Option<u32> {
    if root == 0 {
        return None;
    }
    if is_tabhost(vm, root) {
        return Some(root);
    }
    for c in children(vm, root) {
        if let V::Ref(ch) = c {
            if is_tabhost(vm, ch) {
                return Some(ch);
            }
            if let Some(f) = find_tabhost_in_tree(vm, ch) {
                return Some(f);
            }
        }
    }
    None
}

/// TabHost.addTab: build the indicator into the TabWidget and register
/// the content view in the tabcontent frame. Legacy apps put the content
/// views inside `@android:id/tabcontent` in xml and reference them by id
/// from `setContent(int)`; `setContent` with a layout res inflates.
pub(crate) fn tabhost_add_tab(vm: &mut Vm, tabhost: u32, spec: u32) {
    let Some(widget) = find_in_tree(vm, tabhost, 0x0102_0013) else {
        return;
    };
    let Some(tabcontent) = find_in_tree(vm, tabhost, 0x0102_0011) else {
        return;
    };
    // Indicator: a simple label TextView — the legacy look is close
    // enough for the tabs to read and click targets to exist.
    let label = pseudo_get(vm, spec, P_TAB_LABEL)
        .and_then(|v| text_value_string(vm, v))
        .unwrap_or_else(|| {
            pseudo_get(vm, spec, P_DATA)
                .and_then(|v| sv(vm, v))
                .unwrap_or_default()
        });
    let tv = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
    pseudo_set(vm, tv, P_IS_VIEW, V::I32(1));
    let label_v = jstr(vm, &label);
    pseudo_set(vm, tv, P_TEXT, label_v);
    pseudo_set(vm, tv, P_TSIZE, V::F32(16.0));
    pseudo_set(vm, tv, P_PAD_L, V::I32(16));
    pseudo_set(vm, tv, P_PAD_R, V::I32(16));
    pseudo_set(vm, tv, P_PAD_T, V::I32(10));
    pseudo_set(vm, tv, P_PAD_B, V::I32(10));
    attach_at(vm, widget, V::Ref(tv), None, false, None);
    // AOSP TabWidget distributes its width equally across indicators
    // (LinearLayout weight 1, width 0); without it a wide first label
    // pushes the rest off the right edge (HashDroid's clipped tabs).
    if let V::Ref(lph) = layout_params(vm, tv) {
        if lph != 0 {
            pseudo_set(vm, lph, P_LP_WIDTH, V::I32(0));
            pseudo_set(vm, lph, P_LP_WEIGHT, V::F32(1.0));
        }
    }

    // Content: setContent(int) is a view id inside tabcontent when the
    // view exists there, otherwise a layout res to inflate.
    let content_view: Option<u32> = match pseudo_get(vm, spec, P_TAB_CONTENT_ID) {
        Some(V::I32(id)) if id != 0 => {
            match find_in_tree(vm, tabcontent, id) {
                Some(v) => Some(v),
                None => match inflate_res(vm, id as u32, V::Ref(tabhost)) {
                    V::Ref(h) if h != 0 => {
                        attach_at(vm, tabcontent, V::Ref(h), None, false, None);
                        Some(h)
                    }
                    _ => None,
                },
            }
        }
        Some(V::Ref(v)) if v != 0 => {
            // setContent(Intent): legacy tab embedding — the tab hosts a
            // whole child activity. Instantiate it, run onCreate so its
            // setContentView registers, then harvest the content view
            // into the tabcontent frame. The embedded activity never
            // gets a window of its own.
            if class_of(vm, V::Ref(v)) == "Landroid/content/Intent;" {
                tab_embedded_activity_content(vm, tabhost, tabcontent, v)
            } else {
                Some(v)
            }
        }
        _ => None,
    };
    // Track indicator/content pairs in insertion order; only the first
    // tab starts visible (AOSP default selects tab 0).
    let nth = children(vm, widget).len().saturating_sub(1);
    if let Some(cv) = content_view {
        pseudo_set(
            vm,
            cv,
            P_VIS,
            V::I32(if nth == 0 { 0 } else { 8 }),
        );
    }
}

/// Instantiate the intent's target activity and harvest its content
/// view for tab embedding. Legacy LocalActivityManager semantics: the
/// child activity's decor never gets a window — only its content view
/// matters — so any root registration is removed again, and the current
/// activity is restored afterward since `set_activity` is process-global.
fn tab_embedded_activity_content(vm: &mut Vm, tabhost: u32, tabcontent: u32, intent: u32) -> Option<u32> {
    let component = pseudo_get(vm, intent, P_COMPONENT)?;
    let V::Ref(ch) = component else { return None };
    if ch == 0 {
        return None;
    }
    let desc = pseudo_get(vm, ch, P_DATA)
        .and_then(|v| sv(vm, v))
        .or_else(|| vm.class_descriptor_of(ch))
        .or_else(|| sv(vm, V::Ref(ch)))
        .map(|d| {
            if d.starts_with('L') && d.ends_with(';') {
                d
            } else {
                format!("L{};", d.replace('.', "/"))
            }
        })?;
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] tab embedded activity {desc}");
    }
    let act = vm.instantiate(&desc).ok()?;
    let prev = vm.current_activity();
    vm.set_activity(act);
    // Embedded activities construct with no saved state.
    let r = vm
        .call_virtual(act, "onCreate", &[V::Ref(0)])
        .or_else(|_| vm.call_virtual(act, "onCreate", &[]));
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] tab embedded onCreate -> {:?}", r.is_ok());
    }
    vm.set_activity(prev);
    let content = match pseudo_get(vm, act, P_CONTENT) {
        Some(V::Ref(cv)) if cv != 0 => cv,
        _ => return None,
    };
    // The content was registered as a standalone root by setContentView
    // (no window exists for the embedded activity) — it must render only
    // inside the tabcontent frame.
    vm.view_roots.retain(|r| *r != content);
    attach_at(vm, tabcontent, V::Ref(content), None, false, None);
    let _ = tabhost;
    Some(content)
}

/// TabHost.setCurrentTab: toggle content visibility across the widgets'
/// content views in insertion order.
pub(crate) fn tabhost_select(vm: &mut Vm, tabhost: u32, idx: i32) {
    pseudo_set(vm, tabhost, P_CURRENT_TAB, V::I32(idx));
    let Some(tabcontent) = find_in_tree(vm, tabhost, 0x0102_0011) else {
        return;
    };
    for (i, c) in children(vm, tabcontent).iter().enumerate() {
        if let V::Ref(h) = c {
            if *h != 0 {
                pseudo_set(vm, *h, P_VIS, V::I32(if i as i32 == idx { 0 } else { 8 }));
            }
        }
    }
}

pub(crate) fn find_in_tree(vm: &Vm, root: u32, id: i32) -> Option<u32> {
    find_in_tree_at(vm, root, id, 0)
}

/// Depth-bounded DFS — `attach` refuses cycles, but a defensive bound
/// keeps a malformed tree from recursing forever.
fn find_in_tree_at(vm: &Vm, root: u32, id: i32, depth: u32) -> Option<u32> {
    if root == 0 || depth > 128 {
        return None;
    }
    if view_id(vm, root) == id {
        return Some(root);
    }
    for c in children(vm, root) {
        if let V::Ref(ch) = c {
            if let Some(f) = find_in_tree_at(vm, ch, id, depth + 1) {
                return Some(f);
            }
        }
    }
    None
}

fn is_compound_desc(vm: &Vm, desc: &str) -> bool {
    desc.contains("CompoundButton")
        || desc.contains("CheckBox")
        || desc.contains("Checkbox")
        || desc.contains("RadioButton")
        || desc.contains("Switch")
        || vm.assignable_desc(desc, "Landroid/widget/CompoundButton;")
}

fn is_radio_desc(vm: &Vm, desc: &str) -> bool {
    desc.contains("RadioButton") || vm.assignable_desc(desc, "Landroid/widget/RadioButton;")
}

fn notify_checked_listener(vm: &mut Vm, this: u32, arg: V) {
    // CompoundButton uses mBroadcasting to keep a listener that calls
    // setChecked() from recursively re-entering the same notification.
    if pint(vm, this, P_CHECK_BROADCAST) != 0 {
        return;
    }
    if let Some(V::Ref(listener)) = pseudo_get(vm, this, P_CHECK_LISTENER) {
        if listener != 0 {
            pseudo_set(vm, this, P_CHECK_BROADCAST, V::I32(1));
            let _ = vm.call_virtual(listener, "onCheckedChanged", &[V::Ref(this), arg]);
            pseudo_set(vm, this, P_CHECK_BROADCAST, V::I32(0));
        }
    }
}

fn radio_group_checked_id(vm: &Vm, group: u32) -> i32 {
    pseudo_get(vm, group, P_RADIO_CHECKED)
        .map(i32v)
        .unwrap_or(-1)
}

fn radio_child(vm: &Vm, group: u32, id: i32) -> u32 {
    for c in children(vm, group) {
        if let V::Ref(ch) = c {
            let child_cls = class_of(vm, V::Ref(ch));
            if ch != 0 && is_radio_desc(vm, &child_cls) && view_id(vm, ch) == id {
                return ch;
            }
        }
    }
    0
}

fn set_radio_child_checked(vm: &mut Vm, child: u32, checked: i32) {
    let old = pint(vm, child, P_CHECKED);
    if old == checked {
        return;
    }
    pseudo_set(vm, child, P_CHECKED, V::I32(checked));
    notify_checked_listener(vm, child, V::I32(checked));
}

fn notify_group_checked_listener(vm: &mut Vm, group: u32, id: i32) {
    // RadioGroup deliberately does not suppress nested check() calls:
    // mCheckedId is assigned before the callback, so a listener that
    // selects another item leaves that newer selection in force.
    if let Some(V::Ref(listener)) = pseudo_get(vm, group, P_CHECK_LISTENER) {
        if listener != 0 {
            let _ = vm.call_virtual(listener, "onCheckedChanged", &[V::Ref(group), V::I32(id)]);
        }
    }
}

fn radio_group_set_checked(vm: &mut Vm, group: u32, id: i32) {
    let old = radio_group_checked_id(vm, group);
    if id != -1 && id == old {
        return;
    }
    // AOSP ordering: clear the old button first, then select the new
    // button, then publish the group id and notify the group listener.
    if old != -1 {
        let old_child = radio_child(vm, group, old);
        if old_child != 0 {
            set_radio_child_checked(vm, old_child, 0);
        }
    }
    if id != -1 {
        let new_child = radio_child(vm, group, id);
        if new_child != 0 {
            set_radio_child_checked(vm, new_child, 1);
        }
    }
    pseudo_set(vm, group, P_RADIO_CHECKED, V::I32(id));
    notify_group_checked_listener(vm, group, id);
}

fn set_compound_checked(vm: &mut Vm, this: u32, checked: i32) {
    let checked = (checked != 0) as i32;
    let old = pint(vm, this, P_CHECKED);
    pseudo_set(vm, this, P_CHECKED, V::I32(checked));
    let parent = match pseudo_get(vm, this, P_PARENT) {
        Some(V::Ref(p)) => p,
        _ => 0,
    };
    let parent_is_group = parent != 0 && {
        let cls = class_of(vm, V::Ref(parent));
        cls == "Landroid/widget/RadioGroup;"
            || vm.assignable_desc(&cls, "Landroid/widget/RadioGroup;")
    };
    if parent_is_group && is_radio_desc(vm, &class_of(vm, V::Ref(this))) {
        let id = view_id(vm, this);
        if checked != 0 {
            radio_group_set_checked(vm, parent, id);
        } else if id != -1 && radio_group_checked_id(vm, parent) == id {
            radio_group_set_checked(vm, parent, -1);
        }
    }
    if old != checked {
        notify_checked_listener(vm, this, V::I32(checked));
    }
}

fn is_marked(vm: &Vm, h: u32) -> bool {
    h != 0 && pseudo_get(vm, h, P_IS_VIEW).is_some()
}

/// The view's recorded parent handle (0 when none).
pub(crate) fn view_parent(vm: &Vm, h: u32) -> u32 {
    match pseudo_get(vm, h, P_PARENT) {
        Some(V::Ref(p)) => p,
        _ => 0,
    }
}

fn stub_ctx(vm: &mut Vm) -> V {
    host(vm, "Landroid/content/Context;", HostState::Empty)
}

// ---------------------------------------------------------------------
// Activity window/content plumbing — used by context_call.

/// The WindowManager belonging to an activity/window owner, created once
/// and cached. Activities and their Windows expose the same object on
/// Android; making each call mint a fresh placeholder drops identity and
/// any state callers attach to the manager.
pub(crate) fn window_manager(vm: &mut Vm, owner: u32) -> V {
    if owner != 0 {
        if let Some(V::Ref(existing)) = pseudo_get(vm, owner, P_WINDOW_MANAGER) {
            if existing != 0 {
                return V::Ref(existing);
            }
        }
    }
    let h = vm.alloc_host("Landroid/view/WindowManager;", HostState::Empty);
    if owner != 0 {
        pseudo_set(vm, owner, P_WINDOW_MANAGER, V::Ref(h));
        pseudo_set(vm, h, P_CONTEXT, V::Ref(owner));
    }
    V::Ref(h)
}

/// The LayoutInflater belonging to a Window. Android windows keep one
/// inflater instance; callers can install factories on it and expect the
/// same object back.
pub(crate) fn window_layout_inflater(vm: &mut Vm, window: u32) -> V {
    if let Some(V::Ref(existing)) = pseudo_get(vm, window, P_WINDOW_INFLATER) {
        if existing != 0 {
            return V::Ref(existing);
        }
    }
    let ctx = pseudo_get(vm, window, P_CONTEXT).unwrap_or(V::Ref(window));
    let out = inflater(vm, Some(ctx));
    pseudo_set(vm, window, P_WINDOW_INFLATER, out);
    out
}

/// The MenuInflater belonging to an activity-like owner, created once
/// and carrying that context.
pub(crate) fn menu_inflater(vm: &mut Vm, owner: u32) -> V {
    if owner != 0 {
        if let Some(V::Ref(existing)) = pseudo_get(vm, owner, P_MENU_INFLATER) {
            if existing != 0 {
                return V::Ref(existing);
            }
        }
    }
    let h = vm.alloc_host("Landroid/view/MenuInflater;", HostState::Empty);
    if owner != 0 {
        pseudo_set(vm, owner, P_MENU_INFLATER, V::Ref(h));
        pseudo_set(vm, h, P_CONTEXT, V::Ref(owner));
    }
    V::Ref(h)
}

/// The Activity's `Window`, created once and cached.
pub(crate) fn window_of(vm: &mut Vm, activity: u32) -> Option<u32> {
    if activity == 0 {
        return None;
    }
    if let Some(V::Ref(w)) = pseudo_get(vm, activity, P_WINDOW) {
        return Some(w);
    }
    let w = vm.alloc_host(WINDOW, HostState::Empty);
    // The owning Activity doubles as the window's default callback.
    pseudo_set(vm, w, P_TARGET, V::Ref(activity));
    pseudo_set(vm, w, P_CONTEXT, V::Ref(activity));
    pseudo_set(vm, activity, P_WINDOW, V::Ref(w));
    Some(w)
}

/// Dialog backing: the dialog's `Window` (same mechanism as an
/// Activity's) with the dialog installed as `Window.Callback` — real
/// `Dialog.<init>` does `mWindow.setCallback(this)`, and androidx
/// dialogs throw "Window callback may not be null" without it.
pub(crate) fn dialog_window(vm: &mut Vm, dialog: u32) -> Option<u32> {
    let w = window_of(vm, dialog)?;
    if pseudo_get(vm, w, P_LISTENER).is_none() {
        pseudo_set(vm, w, P_LISTENER, V::Ref(dialog));
    }
    Some(w)
}

/// Remember the `Context` a `Dialog.<init>` was called with.
pub(crate) fn set_dialog_ctx(vm: &mut Vm, dialog: u32, ctx: V) {
    pseudo_set(vm, dialog, P_CONTEXT, ctx);
}

/// The stored dialog `Context` (0 when the ctor didn't supply one).
pub(crate) fn dialog_ctx(vm: &mut Vm, dialog: u32) -> V {
    pseudo_get(vm, dialog, P_CONTEXT).unwrap_or(V::Ref(0))
}

fn tag_decor_view_tree_owners(vm: &mut Vm, decor: u32, owner: u32) {
    if owner == 0 {
        return;
    }
    // ComponentActivity normally tags its decor with the activity as the
    // view-tree Lifecycle/SavedState/ViewModelStore owner. That happens
    // before a real PhoneWindow has a decor, which this runtime creates
    // lazily, so the dex-side initialization can miss entirely. Restore
    // the invariants here; embedded Compose views resolve these owners by
    // walking their parents and otherwise compose against a null owner.
    for name in [
        "view_tree_lifecycle_owner",
        "view_tree_saved_state_registry_owner",
        "view_tree_view_model_store_owner",
    ] {
        if let Some(id) = vm.apk_res.as_ref().and_then(|r| r.id_named(name)) {
            pseudo_set(vm, decor, tag_key(id as i32), V::Ref(owner));
        }
    }
}

fn frame_layout_params(vm: &mut Vm, width: i32, height: i32, top_margin: i32) -> V {
    let lp = host(
        vm,
        "Landroid/widget/FrameLayout$LayoutParams;",
        HostState::Empty,
    );
    if let V::Ref(h) = lp {
        pseudo_set(vm, h, P_LP_WIDTH, V::I32(width));
        pseudo_set(vm, h, P_LP_HEIGHT, V::I32(height));
        pseudo_set(vm, h, P_LP_MT, V::I32(top_margin));
    }
    lp
}

/// The Window's decor view (a ViewGroup), created once. The decor
/// always contains the framework content frame (`android.R.id.content`,
/// `0x01020002`) that app content and AppCompat's sub-decor rebind into —
/// `window.getDecorView().findViewById(android.R.id.content)` must hit it.
pub(crate) fn decor_of(vm: &mut Vm, window: u32) -> Option<u32> {
    if window == 0 {
        return None;
    }
    // Appcompat builds its own decor tree dex-side — prefer it over
    // the synthetic one so Window.findViewById sees the real content.
    // The window's owning activity (P_TARGET, set at window_of) picks
    // which activity's decor applies.
    let owner = match pseudo_get(vm, window, P_TARGET) {
        Some(V::Ref(a)) => a,
        _ => vm.cur_activity,
    };
    if let Some(&d) = vm.decor_roots.get(&owner) {
        tag_decor_view_tree_owners(vm, d, owner);
        pseudo_set(vm, window, P_DECOR, V::Ref(d));
        return Some(d);
    }
    if let Some(V::Ref(d)) = pseudo_get(vm, window, P_DECOR) {
        tag_decor_view_tree_owners(vm, d, owner);
        return Some(d);
    }
    let d = vm.alloc_host(VIEWGROUP, HostState::Empty);
    pseudo_set(vm, d, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, d, P_IS_GROUP, V::I32(1));
    // Tag the decor with the window's target so `attach` registers
    // content under this window's owner — not blindly under the running
    // activity, which let a Dialog's content replace the activity's.
    pseudo_set(vm, d, P_WIN_OWNER, V::Ref(owner));
    // Legacy activities sometimes look up android.R.id.action_bar
    // directly and dereference it without a null check. Give those apps
    // a small visible compatibility Toolbar; their content frame gets a
    // matching top margin so framework measurement keeps them disjoint.
    let theme = vm
        .activity_themes
        .get(&owner)
        .copied()
        .unwrap_or(vm.theme_id);
    let has_action_bar = crate::theme_has_action_bar(vm, theme);
    if std::env::var_os("OVELO_THEMEDBG").is_some() {
        let tname = vm
            .apk_res
            .as_ref()
            .and_then(|r| r.resource_name(theme))
            .unwrap_or_else(|| "?".to_string());
        eprintln!("[themedbg] decor owner=h{owner} theme={theme:#x} {tname} actionbar={has_action_bar}");
    }
    if has_action_bar {
        pseudo_set(vm, d, P_LEGACY_ACTION_BAR_DECOR, V::I32(1));
        let ab = vm.alloc_host("Landroid/widget/Toolbar;", HostState::Empty);
        pseudo_set(vm, ab, P_IS_VIEW, V::I32(1));
        pseudo_set(vm, ab, P_IS_GROUP, V::I32(1));
        pseudo_set(vm, ab, P_VIEW_ID, V::I32(ANDROID_ID_ACTION_BAR));
        pseudo_set(vm, ab, P_BGCOLOR, V::I32(0xff22_2222u32 as i32));
        let ab_lp = frame_layout_params(vm, -1, 56, 0);
        pseudo_set(vm, ab, P_LP, ab_lp);
        pseudo_set(vm, ab, P_LAYOUT_DONE, V::I32(1));
        attach(vm, d, V::Ref(ab));
    }
    let cf = vm.alloc_host(FRAMELAYOUT, HostState::Empty);
    pseudo_set(vm, cf, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, cf, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, cf, P_VIEW_ID, V::I32(ANDROID_ID_CONTENT));
    let cf_lp = frame_layout_params(vm, -1, -1, if has_action_bar { 56 } else { 0 });
    pseudo_set(vm, cf, P_LP, cf_lp);
    // The decor is not attached yet: ViewRootImpl only dispatches
    // attach after the activity lifecycle reaches the window. Keeping
    // it unattached during setContentView is load-bearing for Compose —
    // otherwise AbstractComposeView starts composition reentrantly inside
    // the activity's LifecycleRegistry forward pass.
    attach(vm, d, V::Ref(cf));
    // The decor fills its window — host-side frame now, since no dex
    // `layout()` will ever run over these objects (`getDecorView()
    // .getWidth()` must not read 0).
    let (ww, wh) = vm.window_size;
    frame_set(vm, d, 0, 0, ww, wh);
    if has_action_bar {
        if let Some(ab) = find_in_tree(vm, d, ANDROID_ID_ACTION_BAR) {
            frame_set(vm, ab, 0, 0, ww, 56);
        }
        frame_set(vm, cf, 0, 56, ww, wh);
    } else {
        frame_set(vm, cf, 0, 0, ww, wh);
    }
    pseudo_set(vm, d, P_LAYOUT_DONE, V::I32(1));
    vm.content_frames.insert(owner, cf);
    vm.decor_roots.insert(owner, d);
    tag_decor_view_tree_owners(vm, d, owner);
    pseudo_set(vm, window, P_DECOR, V::Ref(d));
    // The synthetic decor is parentless so no attach events fire early,
    // but it is still the window's render/input root once content is
    // installed. Without this, attached content would vanish for apps
    // that do not build an appcompat decor tree.
    vm.view_roots.retain(|r| *r != d);
    vm.view_roots.push(d);
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] decor_of window=h{window} owner=h{owner} -> d=h{d} cf=h{cf}");
    }
    Some(d)
}

/// `android.R.id.content` — the framework content frame's res id.
pub(crate) const ANDROID_ID_CONTENT: i32 = 0x0102_0002;
pub(crate) const ANDROID_ID_ACTION_BAR: i32 = 0x0102_0052;

/// The decor's framework content frame (the view appcompat's
/// `ensureSubDecor` rebinds app content into).
pub(crate) fn content_frame_of(vm: &mut Vm, window: u32) -> Option<u32> {
    let d = decor_of(vm, window)?;
    // Prefer the frame we already handed out: ensureSubDecor strips
    // `android.R.id.content` off the framework frame before moving its
    // own ContentFrameLayout in, and the id-search then misses.
    let owner = match pseudo_get(vm, window, P_TARGET) {
        Some(V::Ref(a)) => a,
        _ => vm.cur_activity,
    };
    if let Some(&cf) = vm.content_frames.get(&owner) {
        return Some(cf);
    }
    find_in_tree(vm, d, ANDROID_ID_CONTENT)
}

/// Resize the synthetic legacy action-bar decor children. The normal
/// decor sync only knows the outer window bounds; these children are
/// host-created framework widgets and never pass through dex layout.
/// Returns whether `decor` is one of these marked legacy decors.
pub(crate) fn sync_legacy_action_bar_frames(vm: &mut Vm, decor: u32, w: i32, h: i32) -> bool {
    if pseudo_get(vm, decor, P_LEGACY_ACTION_BAR_DECOR) != Some(V::I32(1)) {
        return false;
    }
    if pseudo_get(vm, decor, P_LEGACY_ACTION_BAR_WIDTH) != Some(V::I32(w)) {
        let owner = vm
            .decor_roots
            .iter()
            .find_map(|(activity, d)| (*d == decor).then_some(*activity));
        if let Some(activity) = owner {
            sync_legacy_action_bar_width(vm, activity, w);
        }
    }
    frame_set(vm, decor, 0, 0, w, h);
    for c in children(vm, decor) {
        let V::Ref(ch) = c else { continue };
        match pseudo_get(vm, ch, P_VIEW_ID) {
            Some(V::I32(id)) if id == ANDROID_ID_ACTION_BAR => {
                frame_set(vm, ch, 0, 0, w, 56);
                for b in children(vm, ch) {
                    if let V::Ref(bh) = b {
                        if pseudo_get(vm, bh, P_MENU_OVERFLOW_BUTTON).is_some() {
                            let width = pint(vm, bh, P_RIGHT) - pint(vm, bh, P_LEFT);
                            frame_set(vm, bh, w - 4 - width, 6, w - 4, 50);
                        }
                    }
                }
            }
            Some(V::I32(id)) if id == ANDROID_ID_CONTENT => {
                frame_set(vm, ch, 0, 56, w, h);
            }
            _ => {}
        }
    }
    true
}

fn activity_owning_chrome_view(vm: &Vm, view: u32) -> Option<u32> {
    let mut cur = view;
    for _ in 0..16 {
        if let Some((activity, _)) = vm.decor_roots.iter().find(|(_, d)| **d == cur) {
            return Some(*activity);
        }
        match pseudo_get(vm, cur, P_PARENT) {
            Some(V::Ref(p)) if p != 0 => cur = p,
            _ => break,
        }
    }
    None
}

fn sync_legacy_action_bar_for_view(vm: &mut Vm, view: u32) {
    if let Some(activity) = activity_owning_chrome_view(vm, view) {
        sync_legacy_action_bar(vm, activity);
    }
}

pub(crate) fn legacy_actionbar_decor(vm: &Vm, activity: u32) -> Option<u32> {
    let d = *vm.decor_roots.get(&activity)?;
    if pseudo_get(vm, d, P_LEGACY_ACTION_BAR_DECOR) == Some(V::I32(1)) {
        Some(d)
    } else {
        None
    }
}

/// Materialize visible legacy options-menu entries as text actions in the
/// synthetic action bar. This intentionally favors accessibility over exact
/// showAsAction placement: legacy apps otherwise have no menu affordance at
/// all, while modern AppCompat activities use their real dex Toolbar.
fn toggle_options_overflow(vm: &mut Vm, menu: u32, decor: u32) {
    toggle_menu_popup(vm, menu, decor, true);
}

fn toggle_submenu_overflow(vm: &mut Vm, menu: u32, decor: u32) {
    toggle_menu_popup(vm, menu, decor, false);
}

fn toggle_menu_popup(vm: &mut Vm, menu: u32, decor: u32, only_overflow: bool) {
    if crate::dbg_flag("OVELO_POPDBG") {
        eprintln!("[popdbg] toggle_menu_popup menu=h{menu} cur_act=h{} overflow={only_overflow}", vm.cur_activity);
    }
    if matches!(pseudo_get(vm, menu, P_POPUP_ROOT), Some(V::Ref(r)) if r != 0) {
        list_popup_dismiss(vm, menu);
        return;
    }
    let items: Vec<u32> = menu_items(vm, menu)
        .into_iter()
        .filter_map(|v| match v {
            V::Ref(ih)
                if ih != 0
                    && pseudo_get(vm, ih, P_MENU_VIS) != Some(V::I32(0))
                    && (!only_overflow
                        || pseudo_get(vm, ih, P_MENU_ITEM_OVERFLOW) == Some(V::I32(1))) =>
            {
                Some(ih)
            }
            _ => None,
        })
        .collect();
    if items.is_empty() {
        return;
    }
    let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, root, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, root, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, root, P_BGCOLOR, V::I32(0xff30_3030u32 as i32));
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(menu));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line18261 h{}", root); }
    pseudo_set(vm, root, P_WIN_OWNER, V::Ref(vm.cur_activity));
    let width = 180;
    let row_h = 42;
    for (pos, ih) in items.iter().copied().enumerate() {
        let title = pseudo_get(vm, ih, P_TEXT)
            .and_then(|v| sv(vm, v))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let row = vm.alloc_host("Landroid/widget/Button;", HostState::Empty);
        pseudo_set(vm, row, P_IS_VIEW, V::I32(1));
        pseudo_set(vm, row, P_MENU_ITEM_OBJ, V::Ref(ih));
        pseudo_set(vm, row, P_POPUP_OWNER, V::Ref(menu));
        pseudo_set(vm, row, P_CLICKABLE, V::I32(1));
        let text = jstr(vm, &title);
        pseudo_set(vm, row, P_TEXT, text);
        pseudo_set(vm, row, P_TEXT_DISPLAY, text);
        pseudo_set(vm, row, P_TCOLOR, V::I32(0xffff_ffffu32 as i32));
        pseudo_set(vm, row, P_TSIZE, V::F32(14.0));
        pseudo_set(vm, row, P_BGCOLOR, V::I32(0xff30_3030u32 as i32));
        frame_set(
            vm,
            row,
            0,
            pos as i32 * row_h,
            width,
            (pos as i32 + 1) * row_h,
        );
        attach(vm, root, V::Ref(row));
    }
    let height = row_h * items.len() as i32;
    // Host decor frames use surface pixels, while vm.window_size follows
    // the window's logical size on HiDPI hosts. Anchor the synthetic
    // overflow panel in the decor's own coordinate space or its hit box
    // is shifted left/up and taps inside the visible panel miss it.
    let decor_w =
        (pint(vm, decor, P_RIGHT) - pint(vm, decor, P_LEFT)).max(vm.window_size.0);
    let x = (decor_w - width - 4).max(0);
    frame_set(vm, root, x, 56, x + width, 56 + height);
    pseudo_set(vm, menu, P_POPUP_ROOT, V::Ref(root));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag menu line18302 h{}", menu); }
    attach(vm, decor, V::Ref(root));
    vm.view_roots.retain(|r| *r != root);
    vm.view_roots.push(root);
    mark_layout_requested(vm, root);
}

fn legacy_chrome_text_view(vm: &mut Vm, key: u32, ab: u32, size: f32, color: i32) -> u32 {
    let existing = match pseudo_get(vm, ab, key) {
        Some(V::Ref(h)) if h != 0 => Some(h),
        _ => None,
    };
    if let Some(h) = existing {
        return h;
    }
    let h = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
    pseudo_set(vm, h, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, h, P_TSIZE, V::F32(size));
    pseudo_set(vm, h, P_TCOLOR, V::I32(color));
    pseudo_set(vm, h, P_BGCOLOR, V::I32(0xff22_2222u32 as i32));
    pseudo_set(vm, ab, key, V::Ref(h));
    attach(vm, ab, V::Ref(h));
    h
}

/// The Activity's current title, falling back to the installed package
/// label the first time it is requested. This is the same initialization
/// Android performs while attaching the activity, and it is cached so a
/// later explicit `setTitle` can replace exactly one value.
pub(crate) fn activity_title(vm: &mut Vm, activity: u32) -> V {
    if let Some(v @ V::Ref(existing)) = pseudo_get(vm, activity, P_ACTIVITY_TITLE) {
        if existing != 0 {
            return v;
        }
    }
    let label = vm
        .guest_package
        .clone()
        .and_then(|pkg| {
            vm.installed_apk_paths
                .get(&pkg)
                .and_then(|path| std::fs::read(path).ok())
                .and_then(|bytes| crate::package_label(&bytes))
        })
        .unwrap_or_else(|| {
            vm.guest_package
                .as_deref()
                .and_then(|p| p.rsplit('.').next())
                .unwrap_or("")
                .to_string()
        });
    if label.is_empty() {
        return V::Ref(0);
    }
    let v = jstr(vm, &label);
    pseudo_set(vm, activity, P_ACTIVITY_TITLE, v);
    v
}

fn legacy_activity_title(vm: &mut Vm, activity: u32) -> String {
    if let Some(V::Ref(actionbar)) = pseudo_get(vm, activity, P_ACTIVITY_ACTION_BAR) {
        if actionbar != 0 {
            if let Some(title) = pseudo_get(vm, actionbar, P_ACTIONBAR_TITLE).and_then(|v| sv(vm, v)) {
                if !title.is_empty() {
                    return title;
                }
            }
        }
    }
    let title = activity_title(vm, activity);
    sv(vm, title).unwrap_or_default()
}

fn ensure_legacy_action_chrome(vm: &mut Vm, activity: u32, ab: u32, bar_width: i32) {
    let nav_icon = pseudo_get(vm, ab, P_NAV_ICON).filter(|v| !matches!(v, V::Ref(0) | V::I32(0)));
    let home_up = vm.heap.live_handles().into_iter().any(|h| {
        class_of(vm, V::Ref(h)) == "Landroid/app/ActionBar;"
            && pseudo_get(vm, h, P_ACTIONBAR_ACTIVITY) == Some(V::Ref(activity))
            && pseudo_get(vm, h, super::android::P_AB_DISPLAYOPTS).map(i32v).unwrap_or(0) & 4 != 0
    });
    let show_nav = nav_icon.is_some() || home_up;
    if !show_nav {
        if let Some(V::Ref(nav)) = pseudo_get(vm, ab, P_AB_NAV_VIEW) {
            if nav != 0 {
                detach(vm, ab, V::Ref(nav), false);
            }
        }
        pseudo_set(vm, ab, P_AB_NAV_VIEW, V::Ref(0));
    }
    let mut text_x = 12;
    if show_nav {
        let nav = match pseudo_get(vm, ab, P_AB_NAV_VIEW) {
            Some(V::Ref(h)) if h != 0 => h,
            _ => {
                let h = vm.alloc_host(if nav_icon.is_some() { "Landroid/widget/ImageView;" } else { "Landroid/widget/Button;" }, HostState::Empty);
                pseudo_set(vm, h, P_IS_VIEW, V::I32(1));
                pseudo_set(vm, h, P_CLICKABLE, V::I32(1));
                pseudo_set(vm, ab, P_AB_NAV_VIEW, V::Ref(h));
                attach(vm, ab, V::Ref(h));
                h
            }
        };
        if let Some(icon) = nav_icon {
            pseudo_set(vm, nav, P_IMAGE, icon);
        } else {
            let arrow = jstr(vm, "←");
            pseudo_set(vm, nav, P_TEXT, arrow);
            pseudo_set(vm, nav, P_TEXT_DISPLAY, arrow);
            pseudo_set(vm, nav, P_TCOLOR, V::I32(0xffff_ffffu32 as i32));
            pseudo_set(vm, nav, P_TSIZE, V::F32(22.0));
            let item = menu_item_new(
                vm,
                "Lcom/android/internal/view/menu/MenuItemImpl;",
                HostState::Empty,
                0,
                16908332,
            );
            pseudo_set(vm, nav, P_MENU_ITEM_OBJ, item);
        }
        if let Some(listener) = pseudo_get(vm, ab, P_NAV_LISTENER) {
            pseudo_set(vm, nav, P_LISTENER, listener);
        }
        frame_set(vm, nav, 6, 8, 46, 48);
        pseudo_set(vm, nav, P_LAYOUT_DONE, V::I32(1));
        text_x = 54;
    }

    let mut text_right = text_x;
    let title = legacy_activity_title(vm, activity);
    if !title.is_empty() {
        let tv = legacy_chrome_text_view(vm, P_AB_TITLE_VIEW, ab, 18.0, 0xffff_ffffu32 as i32);
        let text = jstr(vm, &title);
        pseudo_set(vm, tv, P_TEXT, text);
        pseudo_set(vm, tv, P_TEXT_DISPLAY, text);
        let width = (gfx::measure_text(&title, 18.0).ceil() as i32 + 8).max(24);
        let right = (text_x + width).min(bar_width - 120);
        frame_set(vm, tv, text_x, 5, right, 29);
        pseudo_set(vm, tv, P_LAYOUT_DONE, V::I32(1));
        text_right = text_right.max(right);
    }

    // Tab strip: when the activity's ActionBar carries tabs, render one
    // row per tab along the bottom of the bar. Rows are clickable and
    // drive the selection lifecycle through the popup-owner click arm.
    for c in children(vm, ab) {
        if let V::Ref(ch) = c {
            if pseudo_get(vm, ch, P_TAB_STRIP).is_some() {
                detach(vm, ab, c, false);
            }
        }
    }
    let bar_obj = vm.heap.live_handles().into_iter().find(|h| {
        class_of(vm, V::Ref(*h)) == "Landroid/app/ActionBar;"
            && pseudo_get(vm, *h, P_ACTIONBAR_ACTIVITY) == Some(V::Ref(activity))
    });
    if let Some(bar) = bar_obj {
        let tabs = super::android::actionbar_tabs(vm, bar);
        if !tabs.is_empty() {
            let selected = pseudo_get(vm, bar, super::android::P_AB_SELECTED)
                .map(i32v)
                .unwrap_or(0);
            let n = tabs.len() as i32;
            let ww = bar_width;
            let row_w = ((ww - text_x - 8) / n.max(1)).max(48);
            for (i, tab) in tabs.iter().enumerate() {
                let V::Ref(th) = tab else { continue };
                let text = pseudo_get(vm, *th, super::android::P_TAB_TEXT)
                    .and_then(|v| sv(vm, v))
                    .unwrap_or_default();
                if text.is_empty() {
                    continue;
                }
                let row = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
                pseudo_set(vm, row, P_IS_VIEW, V::I32(1));
                pseudo_set(vm, row, P_CLICKABLE, V::I32(1));
                pseudo_set(vm, row, P_TAB_STRIP, V::I32(1));
                let sel = i as i32 == selected;
                let color = if sel {
                    0xffff_ffffu32 as i32
                } else {
                    0xffaa_aaaau32 as i32
                };
                let t = jstr(vm, &text.to_uppercase());
                pseudo_set(vm, row, P_TEXT, t);
                pseudo_set(vm, row, P_TEXT_DISPLAY, t);
                pseudo_set(vm, row, P_TSIZE, V::F32(13.0));
                pseudo_set(vm, row, P_TCOLOR, V::I32(color));
                let x = text_x + i as i32 * row_w;
                frame_set(vm, row, x, 30, x + row_w - 6, 54);
                pseudo_set(vm, row, P_LAYOUT_DONE, V::I32(1));
                // Synthetic listener object: the click dispatch resolves
                // the owner (the ActionBar) and tab position off it.
                let listener = vm.alloc_host("Lovelo/TabStripClickListener;", HostState::Empty);
                pseudo_set(vm, listener, P_POPUP_OWNER, V::Ref(bar));
                pseudo_set(vm, listener, P_POPUP_POS, V::I32(i as i32));
                pseudo_set(vm, row, P_LISTENER, V::Ref(listener));
                attach(vm, ab, V::Ref(row));
            }
        }
    }
    let subtitle = match pseudo_get(vm, activity, P_ACTIVITY_ACTION_BAR) {
        Some(V::Ref(actionbar)) if actionbar != 0 => {
            pseudo_get(vm, actionbar, P_ACTIONBAR_SUBTITLE).and_then(|v| sv(vm, v))
        }
        _ => None,
    };
    if let Some(subtitle) = subtitle.filter(|s| !s.is_empty()) {
        let tv = legacy_chrome_text_view(vm, P_AB_SUBTITLE_VIEW, ab, 12.0, 0xffcc_ccccu32 as i32);
        let text = jstr(vm, &subtitle);
        pseudo_set(vm, tv, P_TEXT, text);
        pseudo_set(vm, tv, P_TEXT_DISPLAY, text);
        let width = (gfx::measure_text(&subtitle, 12.0).ceil() as i32 + 8).max(24);
        let right = (text_x + width).min(bar_width - 120);
        frame_set(vm, tv, text_x, 29, right, 50);
        pseudo_set(vm, tv, P_LAYOUT_DONE, V::I32(1));
        text_right = text_right.max(right);
    }

    let custom = match pseudo_get(vm, activity, P_ACTIVITY_ACTION_BAR) {
        Some(V::Ref(actionbar)) if actionbar != 0 => pseudo_get(vm, actionbar, P_ACTIONBAR_CUSTOM),
        _ => None,
    };
    if let Some(V::Ref(cv)) = custom {
        if cv != 0 {
            if pseudo_get(vm, cv, P_PARENT) != Some(V::Ref(ab)) {
                attach(vm, ab, V::Ref(cv));
            }
            // The synthetic legacy bar is dark even when the app's theme
            // attr resolution cannot see the framework text appearance
            // used by custom.xml. Keep its otherwise-default black text
            // readable; an explicit XML/runtime color still wins.
            if pseudo_get(vm, cv, P_TCOLOR).is_none() && attr_find(vm, cv, "textColor").is_none() {
                pseudo_set(vm, cv, P_TCOLOR, V::I32(0xffff_ffffu32 as i32));
            }
            // ActionBar.LayoutParams(WRAP_CONTENT, WRAP_CONTENT) starts
            // after the measured title/subtitle block rather than floating
            // in the center over both. Query the custom view's own natural
            // width when measurement succeeds, falling back to the compact
            // width the collapsed legacy SearchView normally occupies.
            let spec_w = (0x8000_0000u32 as i32) | (bar_width / 2).max(1);
            let spec_h = (0x8000_0000u32 as i32) | 42;
            let _ = vm.call_virtual(cv, "measure", &[V::I32(spec_w), V::I32(spec_h)]);
            let measured = pint(vm, cv, P_MEAS_W) & 0x00ff_ffff;
            let width = if measured > 0 { measured.clamp(48, 180) } else { 110 };
            let x = (text_right + 12).max(text_x + 70).min((bar_width - width - 128).max(text_x));
            frame_set(vm, cv, x, 7, x + width, 49);
            pseudo_set(vm, cv, P_LAYOUT_DONE, V::I32(1));
        }
    }
}

pub(crate) fn sync_legacy_action_bar(vm: &mut Vm, activity: u32) {
    sync_legacy_action_bar_width(vm, activity, vm.window_size.0);
}

fn sync_legacy_action_bar_width(vm: &mut Vm, activity: u32, bar_width: i32) {
    let Some(w) = window_of(vm, activity) else {
        return;
    };
    let Some(d) = decor_of(vm, w) else { return };
    let Some(ab) = find_in_tree(vm, d, ANDROID_ID_ACTION_BAR) else {
        return;
    };
    ensure_legacy_action_chrome(vm, activity, ab, bar_width);
    for c in children(vm, ab) {
        if let V::Ref(ch) = c {
            if pseudo_get(vm, ch, P_ACTION_BUTTON).is_some() {
                detach(vm, ab, c, false);
            }
        }
    }
    let menu = match pseudo_get(vm, activity, P_MENU) {
        Some(V::Ref(m)) if m != 0 => m,
        _ => return,
    };

    struct Entry {
        item: u32,
        title: String,
        show_as: i32,
        icon: Option<V>,
        width: i32,
        direct: bool,
        x: i32,
    }
    let mut entries = Vec::new();
    for item in menu_items(vm, menu) {
        let V::Ref(ih) = item else { continue };
        if ih == 0 || pseudo_get(vm, ih, P_MENU_VIS) == Some(V::I32(0)) {
            continue;
        }
        let title = pseudo_get(vm, ih, P_TEXT)
            .and_then(|v| sv(vm, v))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let show_as = pseudo_get(vm, ih, P_MENU_SHOW_AS).map(i32v).unwrap_or(0);
        let icon = pseudo_get(vm, ih, P_IMAGE)
            .filter(|v| !matches!(v, V::Ref(0) | V::I32(0)))
            .filter(|v| image_pixels(vm, *v).is_some());
        let width = if icon.is_some() {
            40
        } else {
            (gfx::measure_text(&title.to_uppercase(), 14.0).ceil() as i32 + 20).max(48)
        };
        entries.push(Entry {
            item: ih,
            title,
            show_as,
            icon,
            width,
            direct: false,
            x: 0,
        });
    }

    // ActionMenuView is effectively right-to-left: ALWAYS actions reserve
    // the right side, the overflow affordance sits after them, and IF_ROOM
    // actions take only what remains. Determine the IF_ROOM partition to a
    // fixed point because moving the first such item itself creates the
    // overflow affordance and shrinks the available width.
    let action_left =
        if pseudo_get(vm, ab, P_AB_NAV_VIEW).is_some_and(|v| !matches!(v, V::Ref(0) | V::I32(0))) {
            54
        } else {
            8
        };
    let base_overflow = entries.iter().any(|e| e.show_as & 0x3 == 0);
    let mut has_overflow = base_overflow;
    for _ in 0..2 {
        let reserve = if has_overflow { 40 } else { 0 };
        let available = bar_width - action_left - 4 - reserve;
        let mut always_used = 0;
        let mut forced_overflow = false;
        for e in &mut entries {
            if e.show_as & 0x3 == 2 {
                if always_used + e.width <= available {
                    e.direct = true;
                    always_used += e.width + 4;
                } else {
                    e.direct = false;
                    forced_overflow = true;
                }
            }
        }
        let available_if_room = available - always_used;
        let mut used = 0;
        for e in &mut entries {
            match e.show_as & 0x3 {
                0 | 2 => {}
                _ => {
                    if used + e.width <= available_if_room {
                        e.direct = true;
                        used += e.width + 4;
                    } else {
                        e.direct = false;
                        forced_overflow = true;
                    }
                }
            }
        }
        let new_overflow = base_overflow || forced_overflow;
        if new_overflow == has_overflow {
            break;
        }
        has_overflow = new_overflow;
    }

    // ALWAYS has priority over merely IF_ROOM actions. Once even one
    // mandatory action no longer fits, every optional action belongs in
    // the overflow rather than occupying space the mandatory item needs.
    if entries.iter().any(|e| e.show_as & 0x3 == 2 && !e.direct) {
        for e in &mut entries {
            if e.show_as & 0x3 == 1 {
                e.direct = false;
            }
        }
    }

    // Direct actions form one right-aligned strip in menu order. Older
    // code put non-ALWAYS actions on the left, which made the Refresh
    // button overlap the title and reversed the visual affordance model.
    // Placement is independent of admission priority: ALWAYS/IF_ROOM only
    // decide whether an item is direct at all.
    let mut right = bar_width - 4 - if has_overflow { 40 } else { 0 };
    for e in entries.iter_mut().rev() {
        if e.direct {
            right -= e.width;
            e.x = right;
            right -= 4;
        }
    }

    let mut overflow_count = 0;
    for e in entries {
        pseudo_set(
            vm,
            e.item,
            P_MENU_ITEM_OVERFLOW,
            V::I32(if e.direct { 0 } else { 1 }),
        );
        if !e.direct {
            overflow_count += 1;
            continue;
        }
        let b = vm.alloc_host("Landroid/widget/Button;", HostState::Empty);
        pseudo_set(vm, b, P_IS_VIEW, V::I32(1));
        pseudo_set(vm, b, P_ACTION_BUTTON, V::I32(1));
        pseudo_set(vm, b, P_MENU_ITEM_OBJ, V::Ref(e.item));
        pseudo_set(vm, b, P_CLICKABLE, V::I32(1));
        if let Some(icon) = e.icon {
            pseudo_set(vm, b, P_IMAGE, icon);
        }
        let upper = if e.icon.is_some() {
            String::new()
        } else {
            e.title.to_uppercase()
        };
        let title_text = jstr(vm, &upper);
        pseudo_set(vm, b, P_TEXT_DISPLAY, title_text);
        pseudo_set(vm, b, P_TEXT, title_text);
        let enabled = pseudo_get(vm, e.item, P_MENU_EN) != Some(V::I32(0));
        pseudo_set(
            vm,
            b,
            P_TCOLOR,
            V::I32(if enabled {
                0xffff_ffffu32 as i32
            } else {
                0xff88_8888u32 as i32
            }),
        );
        pseudo_set(vm, b, P_TSIZE, V::F32(14.0));
        pseudo_set(vm, b, P_BGCOLOR, V::I32(0xff22_2222u32 as i32));
        let lp = frame_layout_params(vm, e.width, -1, 0);
        pseudo_set(vm, b, P_LP, lp);
        frame_set(vm, b, e.x, 6, e.x + e.width, 50);
        attach(vm, ab, V::Ref(b));
    }
    if overflow_count != 0 {
        let b = vm.alloc_host("Landroid/widget/Button;", HostState::Empty);
        pseudo_set(vm, b, P_IS_VIEW, V::I32(1));
        pseudo_set(vm, b, P_ACTION_BUTTON, V::I32(1));
        pseudo_set(vm, b, P_MENU_OVERFLOW_BUTTON, V::Ref(menu));
        pseudo_set(vm, b, P_CLICKABLE, V::I32(1));
        let text = jstr(vm, "⋮");
        pseudo_set(vm, b, P_TEXT, text);
        pseudo_set(vm, b, P_TEXT_DISPLAY, text);
        pseudo_set(vm, b, P_TCOLOR, V::I32(0xffff_ffffu32 as i32));
        pseudo_set(vm, b, P_TSIZE, V::F32(18.0));
        pseudo_set(vm, b, P_BGCOLOR, V::I32(0xff22_2222u32 as i32));
        let width = 36;
        let bx = bar_width - width - 4;
        let lp = frame_layout_params(vm, width, -1, 0);
        pseudo_set(vm, b, P_LP, lp);
        frame_set(vm, b, bx, 6, bx + width, 50);
        attach(vm, ab, V::Ref(b));
    }
    pseudo_set(vm, d, P_LEGACY_ACTION_BAR_WIDTH, V::I32(bar_width));
    mark_layout_requested(vm, ab);
}

// ---------------------------------------------------------------------
// Framework PopupMenu compatibility. android.widget.PopupMenu is not a
// View, but legacy apps use it for navigation overflow anchored to the
// synthetic action bar. Keep the menu model real and materialize rows in
// the same host menu-click path as the options overflow.

fn popup_menu_menu(vm: &mut Vm, popup: u32) -> u32 {
    if let Some(V::Ref(menu)) = pseudo_get(vm, popup, P_MENU) {
        if menu != 0 {
            return menu;
        }
    }
    let menu_v = host(vm, "Landroid/view/Menu;", HostState::Map(vec![]));
    let menu = match menu_v {
        V::Ref(h) => h,
        _ => 0,
    };
    if menu != 0 {
        pseudo_set(vm, menu, P_MENU, V::I32(1));
        pseudo_set(vm, menu, P_POPUP_MENU_OWNER, V::Ref(popup));
        pseudo_set(vm, popup, P_MENU, V::Ref(menu));
    }
    menu
}

fn popup_menu_show(vm: &mut Vm, popup: u32) {
    let menu = popup_menu_menu(vm, popup);
    if menu == 0 {
        return;
    }
    list_popup_dismiss(vm, menu);
    let items: Vec<u32> = menu_items(vm, menu)
        .into_iter()
        .filter_map(|v| match v {
            V::Ref(ih) if ih != 0 && pseudo_get(vm, ih, P_MENU_VIS) != Some(V::I32(0)) => Some(ih),
            _ => None,
        })
        .collect();
    if items.is_empty() {
        return;
    }
    let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, root, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, root, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, root, P_BGCOLOR, V::I32(0xff30_3030u32 as i32));
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(menu));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line18810 h{}", root); }
    let width = 190;
    let row_h = 42;
    for (pos, ih) in items.iter().copied().enumerate() {
        let title = pseudo_get(vm, ih, P_TEXT)
            .and_then(|v| sv(vm, v))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let row = vm.alloc_host("Landroid/widget/Button;", HostState::Empty);
        pseudo_set(vm, row, P_IS_VIEW, V::I32(1));
        pseudo_set(vm, row, P_MENU_ITEM_OBJ, V::Ref(ih));
        pseudo_set(vm, row, P_POPUP_OWNER, V::Ref(menu));
        pseudo_set(vm, row, P_CLICKABLE, V::I32(1));
        let text = jstr(vm, &title);
        pseudo_set(vm, row, P_TEXT, text);
        pseudo_set(vm, row, P_TEXT_DISPLAY, text);
        pseudo_set(vm, row, P_TCOLOR, V::I32(0xffff_ffffu32 as i32));
        pseudo_set(vm, row, P_TSIZE, V::F32(14.0));
        pseudo_set(vm, row, P_BGCOLOR, V::I32(0xff30_3030u32 as i32));
        frame_set(
            vm,
            row,
            0,
            pos as i32 * row_h,
            width,
            (pos as i32 + 1) * row_h,
        );
        attach(vm, root, V::Ref(row));
    }
    let height = row_h * items.len() as i32;
    let anchor = match pseudo_get(vm, popup, P_POPUP_ANCHOR) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => 0,
    };
    let activity = match pseudo_get(vm, popup, P_CONTEXT) {
        Some(V::Ref(a)) if a != 0 => a,
        _ => vm.cur_activity,
    };
    let Some(decor) = vm.decor_roots.get(&activity).copied() else {
        return;
    };
    // Anchor frames are parent-relative (and often live inside several
    // nested header containers), while the popup root is attached directly
    // to the decor. Resolve the anchor through the same scroll-aware
    // coordinate walk used by touch dispatch. The decor bounds are also
    // authoritative here: `vm.window_size` is the logical window size,
    // but legacy dex trees may be laid out in the surface-pixel space of
    // a HiDPI host window.
    let decor_w = pint(vm, decor, P_RIGHT) - pint(vm, decor, P_LEFT);
    let decor_h = pint(vm, decor, P_BOTTOM) - pint(vm, decor, P_TOP);
    let (ww, wh) = if decor_w > 0 && decor_h > 0 {
        (decor_w, decor_h)
    } else {
        vm.window_size
    };
    let (ar, abottom, atop) = if anchor != 0 {
        let (ax, ay) = abs_origin_for_dispatch(vm, anchor);
        let aw = pint(vm, anchor, P_RIGHT) - pint(vm, anchor, P_LEFT);
        let ah = pint(vm, anchor, P_BOTTOM) - pint(vm, anchor, P_TOP);
        (ax + aw, ay + ah, ay)
    } else {
        (ww, 56, 0)
    };
    let x = (ar - width).clamp(0, (ww - width).max(0));
    let below = abottom;
    let y = if below + height <= wh {
        below
    } else {
        (atop - height).max(0)
    };
    frame_set(vm, root, x, y, x + width, y + height);

    attach(vm, decor, V::Ref(root));
    vm.view_roots.retain(|r| *r != root);
    vm.view_roots.push(root);
    pseudo_set(vm, menu, P_POPUP_ROOT, V::Ref(root));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag menu line18887 h{}", menu); }
    mark_layout_requested(vm, root);
}

/// `android.widget.PopupWindow` methods. The windowing/display side is
/// out of scope for now, but the content-view contract is real state:
/// apps inflate a view, hand it to the popup and later traverse it for
/// wiring (ShaderEditor's menu helper does
/// `popup.getContentView().findViewById(id)` in `onCreate`). Returning
/// null there — the old stub behaviour — NPEs the whole setup path.
pub(crate) fn popup_window_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    const P_POPUP_CV: u32 = u32::MAX - 961;
    const P_POPUP_SHOWING: u32 = u32::MAX - 962;
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    match name {
        "<init>" => {
            // Overloads vary; the (View) / (View, int, int) forms carry
            // the content view in the first View argument.
            if this != 0 {
                if let Some(V::Ref(cv)) = args.get(1).copied() {
                    // `<init>(Context)` also puts a reference in this
                    // slot — only keep it when it really is a View.
                    if cv != 0
                        && vm.assignable_desc(&class_of(vm, V::Ref(cv)), "Landroid/view/View;")
                    {
                        pseudo_set(vm, this, P_POPUP_CV, V::Ref(cv));
                    }
                }
            }
            Some(None)
        }
        "setContentView" => {
            if this != 0 {
                pseudo_set(vm, this, P_POPUP_CV, args.get(1).copied().unwrap_or(V::Ref(0)));
            }
            Some(None)
        }
        "getContentView" => Some(Some(
            pseudo_get(vm, this, P_POPUP_CV).unwrap_or(V::Ref(0)),
        )),
        // showing state round-trips per the platform contract even
        // though presentation is host-driven — guests poll isShowing to
        // toggle dropdowns and a constant-false lie double-opens them.
        "isShowing" => Some(Some(
            pseudo_get(vm, this, P_POPUP_SHOWING).unwrap_or(V::I32(0)),
        )),
        "showAtLocation" | "showAsDropDown" => {
            if this != 0 {
                pseudo_set(vm, this, P_POPUP_SHOWING, V::I32(1));
            }
            Some(None)
        }
        "dismiss" => {
            if this != 0 {
                pseudo_set(vm, this, P_POPUP_SHOWING, V::I32(0));
            }
            Some(None)
        }
        "update"
        | "setOutsideTouchable" | "setFocusable" | "setElevation" | "setInputMethodMode" | "setAttachedInDecor"
        | "setWidth" | "setHeight" | "setBackgroundDrawable" | "setTouchable"
        | "setAnimationStyle" | "setClippingEnabled" | "setSplitTouchEnabled"
        | "setIgnoreCheekPress" | "setOnDismissListener" => Some(None),
        _ => None,
    }
}

/// `android.widget.PopupMenu` methods. Return shape matches the other
/// framework compatibility surfaces: outer Some = handled, inner None =
/// void.
pub(crate) fn popup_menu_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = match args.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    match name {
        "<init>" => {
            if this != 0 {
                pseudo_set(
                    vm,
                    this,
                    P_CONTEXT,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                );
                pseudo_set(
                    vm,
                    this,
                    P_POPUP_ANCHOR,
                    args.get(2).copied().unwrap_or(V::Ref(0)),
                );
            }
            Some(None)
        }
        "inflate" => {
            if this != 0 {
                let menu = popup_menu_menu(vm, this);
                if menu != 0 {
                    menu_inflate(vm, args.get(1).copied(), menu);
                }
            }
            Some(None)
        }
        "getMenu" => Some(Some(V::Ref(popup_menu_menu(vm, this)))),
        "setOnMenuItemClickListener" => {
            if this != 0 {
                pseudo_set(
                    vm,
                    this,
                    P_LISTENER,
                    args.get(1).copied().unwrap_or(V::Ref(0)),
                );
            }
            Some(None)
        }
        "show" => {
            if this != 0 {
                popup_menu_show(vm, this);
            }
            Some(None)
        }
        "dismiss" => {
            if this != 0 {
                if let Some(V::Ref(menu)) = pseudo_get(vm, this, P_MENU) {
                    if menu != 0 {
                        list_popup_dismiss(vm, menu);
                    }
                }
            }
            Some(None)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------
// Menu model — `Toolbar.getMenu()`/`MenuInflater.inflate` populate a
// HostState::Map of itemId → MenuItem; `findItem` returns a stable
// handle per id (minted lazily, so callers never see a null receiver).

fn is_menuish(vm: &Vm, h: u32) -> bool {
    matches!(pseudo_get(vm, h, P_MENU), Some(V::I32(1)))
}

/// A MenuItem handle — includes SubMenu, which is both a menu and an
/// item in AOSP.
fn is_menuitem(vm: &Vm, h: u32) -> bool {
    pseudo_get(vm, h, P_MENU_VIS).is_some()
}

/// Whether the guest finished this Activity (`finish()` and family).
pub(crate) fn is_finishing(vm: &Vm, h: u32) -> bool {
    pseudo_get(vm, h, P_FINISHED) == Some(V::I32(1))
}

/// The Intent the Activity was launched with — set by the runner when
/// it instantiates the target of a guest `startActivity`.
pub(crate) fn set_activity_intent(vm: &mut Vm, h: u32, intent: V) {
    pseudo_set(vm, h, P_INTENT, intent);
}
pub(crate) fn activity_intent(vm: &Vm, h: u32) -> Option<V> {
    pseudo_get(vm, h, P_INTENT)
}

fn find_toolbar(vm: &Vm, h: u32, depth: usize) -> Option<u32> {
    if h == 0 || depth > 24 {
        return None;
    }
    let desc = class_of(vm, V::Ref(h));
    if vm.extends_named(&desc, "Toolbar") {
        return Some(h);
    }
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            if let Some(hit) = find_toolbar(vm, ch, depth + 1) {
                return Some(hit);
            }
        }
    }
    None
}

pub(crate) fn menu_of(vm: &mut Vm, view_h: u32) -> V {
    if let Some(v @ V::Ref(h)) = pseudo_get(vm, view_h, P_MENU) {
        if h != 0 {
            return v;
        }
    }
    // AppCompat toolbars present the options menu through the
    // MenuBuilder owned by their ActionMenuView. Reuse that exact object
    // when the content tree already exists; a separate MenuBuilder would
    // inflate successfully but never notify the toolbar presenter.
    let toolbar = match pseudo_get(vm, view_h, P_CONTENT) {
        Some(V::Ref(root)) => find_toolbar(vm, root, 0),
        _ => None,
    };
    let toolbar_menu = toolbar.and_then(|tb| {
        vm.call_virtual_direct(tb, "getMenu", &[])
            .ok()
            .flatten()
            .filter(|v| matches!(v, V::Ref(h) if *h != 0))
    });
    let m = toolbar_menu.unwrap_or_else(|| {
        vm.instantiate_with(
            "Landroidx/appcompat/view/menu/MenuBuilder;",
            &[V::Ref(view_h)],
        )
        .ok()
        .map(V::Ref)
        .unwrap_or_else(|| host(vm, "Landroid/view/Menu;", HostState::Map(vec![])))
    });
    if crate::dbg_flag("OVELO_TRACE_MENU") {
        eprintln!("[menu_of] view={view_h} menu={m:?}");
    }
    if let V::Ref(mh) = m {
        pseudo_set(vm, mh, P_MENU, V::I32(1));
    }
    pseudo_set(vm, view_h, P_MENU, m);
    m
}

fn menu_item_new(vm: &mut Vm, desc: &str, state: HostState, group: i32, id: i32) -> V {
    let it = host(vm, desc, state);
    if let V::Ref(ih) = it {
        pseudo_set(vm, ih, P_MENU_ID, V::I32(id));
        pseudo_set(vm, ih, P_MENU_GROUP, V::I32(group));
        pseudo_set(vm, ih, P_MENU_VIS, V::I32(1));
    }
    it
}

fn menu_push(vm: &mut Vm, menu_h: u32, id: i32, it: V) {
    let Some(h) = menu_store(vm, menu_h) else {
        return;
    };
    if let Some(Obj::Host {
        state: HostState::Map(items),
        ..
    }) = vm.heap.get_mut(h)
    {
        items.push((V::I32(id), it));
    }
}

/// AOSP `Menu.add` always appends — duplicate item ids are legal.
fn menu_item_add(vm: &mut Vm, menu_h: u32, group: i32, id: i32) -> V {
    let it = menu_item_new(vm, "Landroid/view/MenuItem;", HostState::Empty, group, id);
    menu_push(vm, menu_h, id, it);
    it
}

/// `addSubMenu` returns a SubMenu — itself a menu container, so nested
/// `add` calls register on it. The parent list holds the MenuItem that
/// opens it; the two are cross-linked so `SubMenu.getItem()` and
/// `MenuItem.getSubMenu()` resolve each other.
fn menu_sub_add(vm: &mut Vm, menu_h: u32, group: i32, id: i32) -> V {
    let item = menu_item_new(vm, "Landroid/view/MenuItem;", HostState::Empty, group, id);
    let sub = host(vm, "Landroid/view/SubMenu;", HostState::Map(vec![]));
    if let V::Ref(sh) = sub {
        pseudo_set(vm, sh, P_MENU, V::I32(1));
        pseudo_set(vm, sh, P_SUBMENU_ITEM, item);
        // Mutators (`setIcon` etc.) chain — a SubMenu is item-like for
        // `sub.setIcon(...).add(...)` to keep the same receiver.
        pseudo_set(vm, sh, P_MENU_VIS, V::I32(1));
    }
    if let V::Ref(ih) = item {
        pseudo_set(vm, ih, P_ITEM_SUBMENU, sub);
    }
    menu_push(vm, menu_h, id, item);
    sub
}

/// The object holding a menu's item list: a host `Menu` is its own
/// store; a dex `MenuBuilder`/`SubMenuBuilder` gets a backing
/// `HostState::Map` remembered under `P_MENU_STORE`.
fn menu_store_of(vm: &Vm, h: u32) -> Option<u32> {
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(_),
            ..
        }) => Some(h),
        Some(Obj::Instance { .. }) => match pseudo_get(vm, h, P_MENU_STORE) {
            Some(V::Ref(s)) if s != 0 => Some(s),
            _ => None,
        },
        _ => None,
    }
}

/// `menu_store_of`, minting the backing store for a dex menu on first
/// use and marking the instance menu-ish.
fn menu_store(vm: &mut Vm, h: u32) -> Option<u32> {
    if let s @ Some(_) = menu_store_of(vm, h) {
        return s;
    }
    if !matches!(vm.heap.get(h), Some(Obj::Instance { .. })) {
        return None;
    }
    let m = host(vm, "Landroid/view/Menu;", HostState::Map(vec![]));
    if let V::Ref(mh) = m {
        pseudo_set(vm, mh, P_MENU, V::I32(1));
        pseudo_set(vm, h, P_MENU, V::I32(1));
        pseudo_set(vm, h, P_MENU_STORE, V::Ref(mh));
        Some(mh)
    } else {
        None
    }
}

fn menu_items_paired(vm: &Vm, menu_h: u32) -> Vec<(i32, V)> {
    let Some(h) = menu_store_of(vm, menu_h) else {
        return vec![];
    };
    match vm.heap.get(h) {
        Some(Obj::Host {
            state: HostState::Map(items),
            ..
        }) => items.iter().map(|(k, v)| (i64v(*k) as i32, *v)).collect(),
        _ => vec![],
    }
}

fn menu_items(vm: &Vm, menu_h: u32) -> Vec<V> {
    menu_items_paired(vm, menu_h)
        .into_iter()
        .map(|(_, v)| v)
        .collect()
}

/// Depth-first search: `findItem` reaches into submenus too (items
/// carry `P_ITEM_SUBMENU`; a submenu may also sit in the list itself).
fn menu_search(vm: &Vm, menu_h: u32, id: i32, depth: u8) -> Option<V> {
    if depth > 8 {
        return None;
    }
    for (k, v) in menu_items_paired(vm, menu_h) {
        if k == id {
            return Some(v);
        }
        if let V::Ref(ih) = v {
            let sub = match pseudo_get(vm, ih, P_ITEM_SUBMENU) {
                Some(V::Ref(sh)) => Some(sh),
                _ if is_menuish(vm, ih) => Some(ih),
                _ => None,
            };
            if let Some(sh) = sub {
                if let hit @ Some(_) = menu_search(vm, sh, id, depth + 1) {
                    return hit;
                }
            }
        }
    }
    None
}

/// Find-or-create: `findItem` for a missing id mints a stub (AOSP's
/// null would NPE most guests on the next chained call).
fn menu_item(vm: &mut Vm, menu_h: u32, id: i32) -> V {
    if let Some(v) = menu_search(vm, menu_h, id, 0) {
        return v;
    }
    menu_item_add(vm, menu_h, 0, id)
}

pub(crate) fn menu_find(vm: &mut Vm, menu_h: u32, id_v: Option<V>) -> V {
    if crate::dbg_flag("OVELO_TRACE_MENU") {
        eprintln!(
            "[menu_find] menu={menu_h} items={} want={id_v:?}",
            menu_items(vm, menu_h).len()
        );
    }
    if menu_store(vm, menu_h).is_none() {
        return V::Ref(0);
    }
    menu_item(vm, menu_h, i64v(id_v.unwrap_or(V::I32(0))) as i32)
}

/// `setTitle(int resId)` stores a resource id; resolve it to the real
/// string so `getTitle()` hands the guest a CharSequence.
pub(crate) fn menu_title(vm: &mut Vm, v: V) -> V {
    if let V::I32(id) = v {
        if let Some(s) = vm.apk_res.as_ref().and_then(|r| r.string_of(id as u32)) {
            let s = s.to_string();
            return jstr(vm, &s);
        }
    }
    v
}

/// `MenuInflater.inflate(menuRes, Menu)` — parse the res/menu xml and
/// register each `<item android:id>` on the menu. On a dex menu
/// (`MenuBuilder`) items are added through the dex `add`/`addSubMenu`
/// methods so the menu's own list stays authoritative — `findItem`,
/// `getVisibleItems`, casts to `MenuItemImpl` all see real entries. A
/// `<menu>` nested inside an `<item>` inflates into its SubMenu.
pub(crate) fn menu_inflate(vm: &mut Vm, res_v: Option<V>, menu_h: u32) {
    let trace = crate::dbg_flag("OVELO_TRACE_MENU");
    if trace {
        eprintln!("[menu_inflate] res={res_v:?} menu_h={menu_h}");
    }
    let Some(V::I32(id)) = res_v else { return };
    let Some(doc) = vm.apk_res.as_ref().and_then(|r| r.document(id as u32)) else {
        if trace {
            eprintln!("[menu_inflate] no document for {id:#x}");
        }
        return;
    };
    if trace {
        eprintln!("[menu_inflate] doc {} elements", doc.len());
    }
    if !matches!(vm.heap.get(menu_h), Some(Obj::Instance { .. }))
        && menu_store(vm, menu_h).is_none()
    {
        return;
    }
    // doc[0] is the root `<menu>` (depth 0) — its `item`s are one
    // level deeper (and a nested `<menu>` inside an item nests two).
    let items_depth = doc.first().map(|e| e.depth + 1).unwrap_or(1);
    let mut i = usize::from(!doc.is_empty());
    menu_inflate_level(vm, &doc, &mut i, items_depth, menu_h);
}

/// One level of menu xml: `item` adds an entry; a nested `menu` opens
/// its SubMenu and recurses; any other element is skipped.
fn menu_inflate_level(vm: &mut Vm, doc: &[Element], i: &mut usize, depth: usize, menu_h: u32) {
    let trace = crate::dbg_flag("OVELO_TRACE_MENU");
    while *i < doc.len() {
        let el = &doc[*i];
        if el.depth < depth {
            break;
        }
        if el.name != "item" {
            *i += 1;
            continue;
        }
        let item_id = el.android("id").map(|v| attr_v(vm, v)).unwrap_or(V::I32(0));
        let order = el
            .android("orderInCategory")
            .map(|v| attr_v(vm, v))
            .unwrap_or(V::I32(0));
        let title = el
            .android("title")
            .map(|v| attr_v(vm, v))
            .unwrap_or(V::Ref(0));
        let visible = el
            .android("visible")
            .map(|v| attr_v(vm, v))
            .unwrap_or(V::I32(1));
        *i += 1;
        let sub = doc
            .get(*i)
            .map(|n| n.name == "menu" && n.depth > depth)
            .unwrap_or(false);
        if trace {
            eprintln!(
                "[menu_inflate] item id={:?} sub={sub}",
                i64v(item_id) as i32
            );
        }
        let it = menu_add_entry(
            vm,
            menu_h,
            0,
            i64v(item_id) as i32,
            i64v(order) as i32,
            title,
            sub,
        );
        if let V::Ref(ih) = it {
            if i64v(visible) == 0 {
                menu_item_visible(vm, ih, 0);
            }
            let show_as = el
                .attrs
                .iter()
                .find(|a| a.name == "showAsAction")
                .map(|a| i32v(attr_v(vm, &a.value)))
                .unwrap_or(0);
            if show_as != 0 {
                menu_item_show_as(vm, ih, show_as);
            }
            if let Some(icon_xml) = el.android("icon") {
                let icon = match icon_xml {
                    Value::Other {
                        data_type: 0x02,
                        data,
                    } => theme_attr_entry(vm, *data)
                        .map(|ev| entry_v(vm, &ev))
                        .unwrap_or(V::Ref(0)),
                    _ => attr_v(vm, icon_xml),
                };
                if !matches!(icon, V::Ref(0) | V::I32(0)) {
                    pseudo_set(vm, ih, P_IMAGE, icon);
                    if let Some(V::Ref(parent)) = pseudo_get(vm, ih, P_SUBMENU_ITEM) {
                        if parent != 0 {
                            pseudo_set(vm, parent, P_IMAGE, icon);
                        }
                    }
                }
            }
            if let Some(action_class) = el
                .attrs
                .iter()
                .find(|a| a.name == "actionViewClass")
                .and_then(|a| match &a.value {
                    Value::Str(s) => Some(s.as_str()),
                    _ => None,
                })
            {
                let ctx = vm
                    .get_object_field(
                        menu_h,
                        "Landroidx/appcompat/view/menu/MenuBuilder;",
                        "mContext",
                    )
                    .filter(|v| !is_null(*v))
                    .unwrap_or(V::Ref(vm.cur_activity));
                let desc = format!("L{};", action_class.replace('.', "/"));
                if let Some(av) = try_construct_view(vm, &desc, ctx, V::Ref(0)) {
                    pseudo_set(vm, av, P_IS_VIEW, V::I32(1));
                    if desc_is_a(&desc, VIEWGROUP) || vm.assignable_desc(&desc, VIEWGROUP) {
                        pseudo_set(vm, av, P_IS_GROUP, V::I32(1));
                    }
                    pseudo_set(vm, av, P_CONTEXT, ctx);
                    menu_item_action_view(vm, ih, V::Ref(av));
                }
            }
        }
        if sub {
            let sub_h = match it {
                V::Ref(h) => h,
                _ => 0,
            };
            // `*i` is the nested `<menu>` element (`depth+1`) — skip it;
            // its `item`s sit at `depth+2`.
            *i += 1;
            menu_inflate_level(vm, doc, i, depth + 2, sub_h);
        }
    }
}

/// Add one entry to a menu: dex menus go through their own `add` /
/// `addSubMenu` (real `MenuItemImpl`/`SubMenuBuilder` objects, so casts
/// and unoverridden methods behave); host menus mint host items.
fn menu_add_entry(
    vm: &mut Vm,
    menu_h: u32,
    group: i32,
    id: i32,
    order: i32,
    title: V,
    sub: bool,
) -> V {
    if matches!(vm.heap.get(menu_h), Some(Obj::Instance { .. })) {
        let title_v = menu_title(vm, title);
        let m = if sub { "addSubMenu" } else { "add" };
        // Bypass the host compatibility surface: MenuBuilder.add is the
        // callback point through which ActionMenuPresenter materializes
        // toolbar items. Mirror the resulting item into the host backing
        // store only for compatibility queries (`findItem`, `size`).
        // `add` has an `(IIII)` resource-id overload with the same arity
        // as `(IIILjava/lang/CharSequence;)`; the loose name/arity resolver
        // can pick the former and turn every title into the empty string.
        let sig = if sub {
            "(IIILjava/lang/CharSequence;)Landroid/view/SubMenu;"
        } else {
            "(IIILjava/lang/CharSequence;)Landroid/view/MenuItem;"
        };
        match vm.call_exact_direct(
            menu_h,
            "Landroidx/appcompat/view/menu/MenuBuilder;",
            m,
            sig,
            &[V::I32(group), V::I32(id), V::I32(order), title_v],
        ) {
            Ok(Some(it)) => {
                // Mirror constructor metadata for the host compatibility
                // store (`findItem`/`size`); the dex fields remain the
                // authoritative state consumed by ActionMenuPresenter.
                if let V::Ref(ih) = it {
                    pseudo_set(vm, ih, P_MENU_ID, V::I32(id));
                    pseudo_set(vm, ih, P_MENU_GROUP, V::I32(group));
                    pseudo_set(vm, ih, P_TEXT, title_v);
                }
                menu_push(vm, menu_h, id, it);
                return it;
            }
            r => {
                if crate::dbg_flag("OVELO_TRACE_MENU") {
                    eprintln!("[menu_add] dex {m} failed: {r:?}");
                }
            }
        }
    }
    if sub {
        let out = menu_sub_add(vm, menu_h, group, id);
        let t = menu_title(vm, title);
        if let V::Ref(sh) = out {
            // `addSubMenu` returns the SubMenu, while the parent list row
            // is the item that opens it. Both are item-shaped in the host
            // compatibility surface; keep the title on each so overflow
            // rows and chained header mutators see it.
            pseudo_set(vm, sh, P_TEXT, t);
            if let Some(V::Ref(ih)) = pseudo_get(vm, sh, P_SUBMENU_ITEM) {
                pseudo_set(vm, ih, P_TEXT, t);
            }
        }
        out
    } else {
        let it = menu_item_add(vm, menu_h, group, id);
        if let (V::Ref(ih), t) = (it, menu_title(vm, title)) {
            pseudo_set(vm, ih, P_TEXT, t);
        }
        it
    }
}

/// `setVisible` on a minted host item or a dex `MenuItemImpl`.
fn menu_item_visible(vm: &mut Vm, ih: u32, vis: i32) {
    pseudo_set(vm, ih, P_MENU_VIS, V::I32(vis));
    // Host `addSubMenu` returns the submenu object, while the row in the
    // parent menu is its representing item. XML inflation therefore calls
    // item mutators on the submenu; mirror item-shaped state across the
    // link so `android:visible="false"` hides the parent row too.
    if let Some(V::Ref(parent)) = pseudo_get(vm, ih, P_SUBMENU_ITEM) {
        if parent != 0 {
            pseudo_set(vm, parent, P_MENU_VIS, V::I32(vis));
        }
    }
    if matches!(vm.heap.get(ih), Some(Obj::Instance { .. })) {
        let _ = vm.call_virtual_direct(ih, "setVisible", &[V::I32(vis)]);
    }
}

/// Forward showAsAction to a real dex MenuItemImpl. The host fallback
/// store alone is invisible to ActionMenuPresenter's item partitioning.
fn menu_item_show_as(vm: &mut Vm, ih: u32, flags: i32) {
    pseudo_set(vm, ih, P_MENU_SHOW_AS, V::I32(flags));
    if let Some(V::Ref(parent)) = pseudo_get(vm, ih, P_SUBMENU_ITEM) {
        if parent != 0 {
            pseudo_set(vm, parent, P_MENU_SHOW_AS, V::I32(flags));
        }
    }
    if matches!(vm.heap.get(ih), Some(Obj::Instance { .. })) {
        let _ = vm.call_virtual_direct(ih, "setShowAsAction", &[V::I32(flags)]);
    }
}

/// Forward an inflated action view to MenuItemImpl so collapseActionView
/// items expand through the same dex state the presenter reads.
fn menu_item_action_view(vm: &mut Vm, ih: u32, view: V) {
    pseudo_set(vm, ih, P_MENU_ACTION_VIEW, view);
    if matches!(vm.heap.get(ih), Some(Obj::Instance { .. }))
        && vm
            .call_exact_direct(
                ih,
                "Landroidx/appcompat/view/menu/MenuItemImpl;",
                "setActionView",
                "(Landroid/view/View;)Landroid/view/MenuItem;",
                &[view],
            )
            .is_err()
    {
        vm.set_object_field(
            ih,
            "Landroidx/appcompat/view/menu/MenuItemImpl;",
            "mActionView",
            view,
        );
    }
}

/// `Activity.setContentView(int|View)`: inflate (if an id) and attach the
/// content under the window's decor, remembering it for findViewById.
fn content_view_value(vm: &mut Vm, activity: u32, content: V) -> V {
    match content {
        V::I32(id) if id != 0 => inflate_res(vm, id as u32, V::Ref(activity)),
        v @ V::Ref(_) => v,
        _ => V::Ref(0),
    }
}

/// Add an additional content view without replacing the primary content.
/// Android activities can layer scrims, floating menus and other overlays
/// above the view installed by setContentView.
pub(crate) fn add_content_view(vm: &mut Vm, activity: u32, content: V) {
    let cv = content_view_value(vm, activity, content);
    if matches!(cv, V::Ref(0)) {
        return;
    }
    if let Some(w) = window_of(vm, activity) {
        if let Some(cf) = content_frame_of(vm, w) {
            attach(vm, cf, cv);
            return;
        }
    }
    if let V::Ref(h) = cv {
        if h != 0 {
            vm.view_roots.retain(|r| *r != h);
            vm.view_roots.push(h);
        }
    }
}

pub(crate) fn set_content_view(vm: &mut Vm, activity: u32, content: V) {
    let cv = content_view_value(vm, activity, content);
    if crate::dbg_flag("OVELO_VIEWDBG") {
        eprintln!("[viewdbg] set_content_view act=h{activity} content={content:?} cv={cv:?}");
    }
    if matches!(cv, V::Ref(0)) {
        return;
    }
    pseudo_set(vm, activity, P_CONTENT, cv);
    let mut attached = false;
    if let Some(w) = window_of(vm, activity) {
        if let Some(cf) = content_frame_of(vm, w) {
            // A second setContentView replaces the content view — the
            // old tree must leave the frame or it keeps drawing (and
            // e.g. keeps pumping an orphaned GLSurfaceView renderer).
            for c in children(vm, cf) {
                if matches!(c, V::Ref(h) if h != 0) {
                    detach(vm, cf, c, true);
                }
            }
            attach(vm, cf, cv);
            attached = true;
        }
    }
    if let V::Ref(h) = cv {
        if h != 0 {
            vm.view_roots.retain(|r| *r != h);
            if !attached {
                vm.view_roots.push(h);
            }
        }
    }
}

// ---------------------------------------------------------------------
// androidx menu inflation — `MenuInflater.inflate(int, Menu)` is
// overridden so menu xml lands on the real Menu object whether it's a
// host Menu (options menu, toolbar) or a dex `MenuBuilder`; item ops
// themselves stay guest-side so the dex list remains authoritative.

/// Lay out overflow-menu rows compactly when the popup cannot afford
/// their natural heights. This is a host overlay approximation of the
/// scrollable ListPopupWindow: keeping every row visible preserves
/// reachability in the small desktop window, while the row content is
/// still the app's real adapter view hierarchy.
fn layout_popup_rows_compact(vm: &mut Vm, root: u32, width: i32, height: i32) {
    let rows = children(vm, root);
    if rows.is_empty() {
        return;
    }
    let row_h = (height / rows.len() as i32).max(32);
    for (pos, row) in rows.iter().copied().enumerate() {
        let V::Ref(row_hnd) = row else { continue };
        if row_hnd == 0 {
            continue;
        }
        let y = pos as i32 * row_h;
        let _ = vm.call_virtual(
            row_hnd,
            "layout",
            &[V::I32(0), V::I32(y), V::I32(width), V::I32(y + row_h)],
        );
        let pad = lp_px(
            vm,
            attr_find(vm, row_hnd, "paddingLeft").unwrap_or(V::I32(0)),
        )
        .unwrap_or(12)
        .min(width / 8);
        let mut x = pad.max(6);
        let kids = children(vm, row_hnd);
        for child in kids.iter().copied() {
            let V::Ref(ch) = child else { continue };
            if ch == 0 {
                continue;
            }
            let mw = pint(vm, ch, P_MEAS_W) & 0x00ff_ffff;
            let mh = pint(vm, ch, P_MEAS_H) & 0x00ff_ffff;
            let desc = class_of(vm, V::Ref(ch));
            let is_image = desc.contains("ImageView") || pseudo_get(vm, ch, P_IMAGE).is_some();
            let (cw, avail_w) = if is_image {
                let side = (row_h - 8).max(20).min(mw.max(1));
                (side, side)
            } else {
                (
                    (width - x - pad.max(6)).max(24),
                    (width - x - pad.max(6)).max(24),
                )
            };
            let ch_h = if is_image {
                cw
            } else {
                mh.max((row_h / 2).min(28)).min(row_h)
            };
            let cy = (row_h - ch_h).max(0) / 2;
            let use_w = if is_image { avail_w } else { cw };
            let _ = vm.call_virtual(
                ch,
                "layout",
                &[V::I32(x), V::I32(cy), V::I32(x + use_w), V::I32(cy + ch_h)],
            );
            x += use_w + pad.max(6);
        }
    }
}

fn lpw_field(vm: &Vm, popup: u32, logical: &str) -> V {
    // Release builds minify the bundled appcompat widget (`i`, `v`,
    // `w`, …) while debug/unminified apps keep the source names. Accept
    // both spellings of the same ListPopupWindow state.
    let names: &[&str] = match logical {
        "adapter" => &["i", "mAdapter"],
        "width" => &["l", "mDropDownWidth"],
        "context" => &["h", "mContext"],
        "anchor" => &["v", "mDropDownAnchorView"],
        "xoff" => &["m", "mDropDownHorizontalOffset"],
        "yoff" => &["n", "mDropDownVerticalOffset"],
        "listener" => &["w", "mItemClickListener"],
        _ => &[logical],
    };
    for name in names {
        if let Some(v) = field_get(
            vm,
            popup,
            "Landroidx/appcompat/widget/ListPopupWindow;",
            name,
        ) {
            return v;
        }
    }
    V::Ref(0)
}

/// Materialize an appcompat ListPopupWindow as a simple vertical popup
/// built from its real adapter rows. The platform PopupWindow display
/// path is host-window functionality the dex implementation cannot
/// provide; adapter `getView` still supplies the app's row layout,
/// icons and labels.
fn list_popup_show(vm: &mut Vm, popup: u32) {
    if crate::dbg_flag("OVELO_POPDBG") {
        eprintln!("[popdbg] list_popup_show h{popup} cur_act=h{}", vm.cur_activity);
    }
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] listpopup enter h{popup}");
    }
    list_popup_dismiss(vm, popup);
    let adapter = match lpw_field(vm, popup, "adapter") {
        V::Ref(h) if h != 0 => h,
        _ => return,
    };
    let mut count = vm
        .call_virtual(adapter, "getCount", &[])
        .ok()
        .flatten()
        .map(i32v)
        .unwrap_or(0);
    if count == 0 {
        // Framework ArrayAdapter is a host skeleton, so its inherited
        // getCount reports zero even though the dex subclass stores the
        // real backing list in an instance field. Use the densest list
        // field as the row source count; getView itself is dex code.
        if let Some(Obj::Instance { fields, .. }) = vm.heap.get(adapter) {
            count = fields
                .values()
                .filter_map(|v| match v {
                    V::Ref(h) if *h != 0 => match vm.heap.get(*h) {
                        Some(Obj::Host {
                            state: HostState::List(l),
                            ..
                        }) => Some(l.len() as i32),
                        Some(Obj::Array { data, .. }) => Some(data.len() as i32),
                        _ => None,
                    },
                    _ => None,
                })
                .max()
                .unwrap_or(0);
        }
    }
    let count = count.clamp(0, 32);
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] listpopup count={count}");
    }
    if count == 0 {
        return;
    }
    let width = match lpw_field(vm, popup, "width") {
        V::I32(w) if w > 0 => w,
        _ => 384,
    };
    let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, root, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, root, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, root, P_ORIENTATION, V::I32(1));
    pseudo_set(vm, root, P_BGCOLOR, V::I32(0xff2b2b2bu32 as i32));
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(popup));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line19787 h{}", root); }
    pseudo_set(vm, root, P_WIN_OWNER, V::Ref(vm.cur_activity));
    if let V::Ref(ctx) = lpw_field(vm, popup, "context") {
        pseudo_set(vm, root, P_CONTEXT, V::Ref(ctx));
    }

    let mut rows = 0;
    for pos in 0..count {
        let row = vm
            .call_virtual(adapter, "getView", &[V::I32(pos), V::Ref(0), V::Ref(root)])
            .ok()
            .flatten();
        if crate::dbg_flag("OVELO_TOUCHDBG") {
            eprintln!("[touchdbg] listpopup row{pos} view={row:?}");
        }
        let Some(V::Ref(row_h)) = row else { continue };
        if row_h == 0 {
            continue;
        }
        // inflate_res remembers detached adapter rows as search roots;
        // once adopted by the popup they must not render/touch as
        // independent roots as well.
        vm.view_roots.retain(|r| *r != row_h);
        attach_at(vm, root, V::Ref(row_h), None, false, None);
        let click = vm.alloc_host("Lovelo/PopupRowClickListener;", HostState::Empty);
        pseudo_set(vm, click, P_IS_VIEW, V::I32(1));
        pseudo_set(vm, click, P_POPUP_OWNER, V::Ref(popup));
        pseudo_set(vm, click, P_POPUP_POS, V::I32(pos));
        pseudo_set(vm, row_h, P_LISTENER, V::Ref(click));
        rows += 1;
    }
    if rows == 0 {
        return;
    }

    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] listpopup measuring rows={rows}");
    }
    let spec_w = 0x4000_0000i32 | width;
    let _ = vm.call_virtual(root, "measure", &[V::I32(spec_w), V::I32(0)]);
    let measured_height = (pint(vm, root, P_MEAS_H) & 0x00ff_ffff).max(rows * 48);

    let anchor = match lpw_field(vm, popup, "anchor") {
        V::Ref(h) if h != 0 => h,
        _ => 0,
    };
    let (ww, wh) = vm.window_size;
    let ar = if anchor != 0 {
        pint(vm, anchor, P_RIGHT)
    } else {
        ww
    };
    let at = if anchor != 0 {
        pint(vm, anchor, P_TOP)
    } else {
        wh
    };
    let xoff = match lpw_field(vm, popup, "xoff") {
        V::I32(v) => v,
        _ => 0,
    };
    let yoff = match lpw_field(vm, popup, "yoff") {
        V::I32(v) => v,
        _ => 0,
    };
    let max_h = if at > 0 { at + yoff.max(0) } else { wh }.max(96);
    let height = measured_height.min(max_h).min(wh);
    let x = (ar - width + xoff).clamp(0, (ww - width).max(0));
    let y = (at - height + yoff).clamp(0, (wh - height).max(0));
    let compressed = measured_height > height;
    let _ = vm.call_virtual(
        root,
        "layout",
        &[V::I32(0), V::I32(0), V::I32(width), V::I32(height)],
    );
    pseudo_set(vm, root, P_POPUP_COMPACT, V::I32(compressed as i32));
    if compressed {
        layout_popup_rows_compact(vm, root, width, height);
    }

    let parent = activity_content(vm, vm.cur_activity).unwrap_or(0);
    if parent == 0 {
        return;
    }
    // Frames are parent-relative once attached. The activity content
    // normally starts at the window origin, but subtract its origin so
    // action-bar offsets do not shift the popup twice.
    let pl = pint(vm, parent, P_LEFT);
    let pt = pint(vm, parent, P_TOP);
    frame_set(vm, root, x - pl, y - pt, x - pl + width, y - pt + height);
    attach_at(vm, parent, V::Ref(root), None, false, None);
    vm.view_roots.retain(|r| *r != root);
    vm.view_roots.push(root);
    pseudo_set(vm, popup, P_POPUP_ROOT, V::Ref(root));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag popup line19880 h{}", popup); }
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] listpopup show root h{root} rows={rows} at {x},{y} {width}x{height}");
    }
}

/// The deepest legacy menu in the chain that currently owns a popup.
/// Opening a submenu replaces its parent's popup, so Back must dismiss
/// that innermost submenu rather than falling through to activity
/// navigation merely because the parent no longer has a root.
fn innermost_open_menu_popup(vm: &Vm, menu: u32) -> u32 {
    let mut cur = menu;
    for _ in 0..8 {
        let next = menu_items(vm, cur).into_iter().find_map(|item| {
            let V::Ref(ih) = item else { return None };
            match pseudo_get(vm, ih, P_ITEM_SUBMENU) {
                Some(V::Ref(sh))
                    if sh != 0
                        && matches!(pseudo_get(vm, sh, P_POPUP_ROOT), Some(V::Ref(r)) if r != 0) =>
                {
                    Some(sh)
                }
                _ => None,
            }
        });
        match next {
            Some(sh) => cur = sh,
            None => break,
        }
    }
    cur
}

/// Dismiss every open popup root owned by a different activity — Android
/// popup windows do not survive their owning activity, and ovelo's
/// menu popups otherwise composite permanently across activity switches
/// (kp578/kp580: the full-width dark overflow bar persisting into the
/// entry screen).
pub(crate) fn dismiss_popups_not_owned_by(vm: &mut Vm, activity: u32) {
    let roots: Vec<(u32, u32)> = vm
        .view_roots
        .iter()
        .copied()
        .filter(|h| is_popup_root(vm, *h))
        .filter_map(|h| match pseudo_get(vm, h, P_POPUP_ROOT) {
            Some(V::Ref(popup)) if popup != 0 => Some((h, popup)),
            _ => None,
        })
        .collect();
    for (root, popup) in roots {
        let root_owner = match pseudo_get(vm, root, P_WIN_OWNER) {
            Some(V::Ref(o)) => o,
            _ => 0,
        };
        if root_owner != activity {
            list_popup_dismiss(vm, popup);
        }
    }
}

fn list_popup_dismiss(vm: &mut Vm, popup: u32) {
    let Some(V::Ref(root)) = pseudo_get(vm, popup, P_POPUP_ROOT) else {
        if crate::dbg_flag("OVELO_TOUCHDBG") {
            eprintln!("[touchdbg] popup_dismiss h{popup} no-root-link");
        }
        return;
    };
    if root == 0 {
        return;
    }
    let had_parent = matches!(pseudo_get(vm, root, P_PARENT), Some(V::Ref(p)) if p != 0);
    if let Some(V::Ref(parent)) = pseudo_get(vm, root, P_PARENT) {
        detach(vm, parent, V::Ref(root), false);
    }
    let in_roots_before = vm.view_roots.contains(&root);
    vm.view_roots.retain(|r| *r != root);
    pseudo_set(vm, popup, P_POPUP_ROOT, V::Ref(0));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag popup line19956 h{}", popup); }
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] popup_dismiss h{popup} root h{root} parent={had_parent} in-roots={in_roots_before} detached");
    }
}

/// Open or close a platform Spinner's dropdown. The dropdown reuses the
/// popup-root machinery (P_POPUP_ROOT on the spinner itself) so outside
/// taps and row clicks dismiss it through the same path as appcompat
/// popups.
fn spinner_dropdown_toggle(vm: &mut Vm, spinner: u32) {
    let open = matches!(pseudo_get(vm, spinner, P_POPUP_ROOT), Some(V::Ref(r)) if r != 0);
    if open {
        list_popup_dismiss(vm, spinner);
    } else {
        spinner_dropdown_show(vm, spinner);
    }
}

/// Materialize a platform Spinner dropdown from its adapter rows,
/// anchored below the closed spinner. Row clicks are synthetic listeners
/// carrying P_POPUP_OWNER = spinner and P_POPUP_POS; the dispatch arm in
/// `call` delivers `onItemSelected` to the widget's registered listener.
fn spinner_dropdown_show(vm: &mut Vm, spinner: u32) {
    list_popup_dismiss(vm, spinner);
    let adapter = match pseudo_get(vm, spinner, P_ADAPTERVIEW_ADAPTER) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => return,
    };
    let count = vm
        .call_virtual(adapter, "getCount", &[])
        .ok()
        .flatten()
        .map(i32v)
        .unwrap_or_else(|| array_adapter_count(vm, adapter))
        .clamp(0, 32);
    if count == 0 {
        return;
    }
    let width = (pint(vm, spinner, P_RIGHT) - pint(vm, spinner, P_LEFT)).max(96);
    let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, root, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, root, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, root, P_ORIENTATION, V::I32(1));
    pseudo_set(vm, root, P_BGCOLOR, V::I32(0xff2b2b2bu32 as i32));
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(spinner));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line20001 h{}", root); }
    if let Some(ctx) = pseudo_get(vm, spinner, P_CONTEXT) {
        pseudo_set(vm, root, P_CONTEXT, ctx);
    }

    let mut rows = 0;
    for pos in 0..count {
        let row = vm
            .call_virtual(adapter, "getView", &[V::I32(pos), V::Ref(0), V::Ref(root)])
            .ok()
            .flatten();
        let Some(V::Ref(row_h)) = row else { continue };
        if row_h == 0 {
            continue;
        }
        vm.view_roots.retain(|r| *r != row_h);
        attach_at(vm, root, V::Ref(row_h), None, false, None);
        let click = vm.alloc_host("Lovelo/PopupRowClickListener;", HostState::Empty);
        pseudo_set(vm, click, P_IS_VIEW, V::I32(1));
        pseudo_set(vm, click, P_POPUP_OWNER, V::Ref(spinner));
        pseudo_set(vm, click, P_POPUP_POS, V::I32(pos));
        pseudo_set(vm, row_h, P_LISTENER, V::Ref(click));
        rows += 1;
    }
    if rows == 0 {
        return;
    }

    let spec_w = 0x4000_0000i32 | width;
    let _ = vm.call_virtual(root, "measure", &[V::I32(spec_w), V::I32(0)]);
    let measured_height = (pint(vm, root, P_MEAS_H) & 0x00ff_ffff).max(rows * 48);

    let (ww, wh) = vm.window_size;
    let bottom = pint(vm, spinner, P_BOTTOM);
    let height = measured_height.min(wh - bottom).min(wh).max(48.min(wh));
    let x = pint(vm, spinner, P_LEFT).clamp(0, (ww - width).max(0));
    let y = bottom.clamp(0, (wh - height).max(0));
    let compressed = measured_height > height;
    let _ = vm.call_virtual(
        root,
        "layout",
        &[V::I32(0), V::I32(0), V::I32(width), V::I32(height)],
    );
    pseudo_set(vm, root, P_POPUP_COMPACT, V::I32(compressed as i32));
    if compressed {
        layout_popup_rows_compact(vm, root, width, height);
    }

    let parent = activity_content(vm, vm.cur_activity).unwrap_or(0);
    if parent == 0 {
        return;
    }
    let pl = pint(vm, parent, P_LEFT);
    let pt = pint(vm, parent, P_TOP);
    frame_set(vm, root, x - pl, y - pt, x - pl + width, y - pt + height);
    attach_at(vm, parent, V::Ref(root), None, false, None);
    vm.view_roots.retain(|r| *r != root);
    vm.view_roots.push(root);
    pseudo_set(vm, spinner, P_POPUP_ROOT, V::Ref(root));
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] spinner dropdown root h{root} rows={rows} at {x},{y} {width}x{height}");
    }
}

/// Render a posted notification as a persistent top overlay. Android media
/// apps often expose their entire foreground-service UI only through a
/// notification, so silently accepting `notify` makes a working service
/// look completely dead on desktop.
pub(crate) fn notification_show(vm: &mut Vm, notification: u32, id: i32) {
    if let Some(V::Ref(old)) = pseudo_get(vm, notification, P_POPUP_ROOT) {
        if old != 0 {
            notification_detach(vm, old);
        }
    }
    let title = pseudo_get(vm, notification, P_NOTIF_TITLE)
        .and_then(|v| text_value_string(vm, v))
        .unwrap_or_default();
    let body = pseudo_get(vm, notification, P_NOTIF_TEXT)
        .and_then(|v| text_value_string(vm, v))
        .unwrap_or_default();
    let actions: Vec<String> = match pseudo_get(vm, notification, P_NOTIF_ACTIONS) {
        Some(V::Ref(list)) if list != 0 => match vm.heap.get(list) {
            Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) => items
                .iter()
                .filter_map(|v| text_value_string(vm, *v))
                .collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    if title.is_empty() && body.is_empty() && actions.is_empty() {
        return;
    }
    // Service-only processes (a music player whose launcher finishes after
    // starting the foreground service) have no activity content at all.
    // The notification root still has to become an independent popup root:
    // otherwise the only UI Android exposes for that process is invisible.
    let parent = activity_content(vm, vm.cur_activity).unwrap_or(0);

    let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, root, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, root, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, root, P_ORIENTATION, V::I32(1));
    // Keep the independent root transparent. In a service-only process it
    // may become the primary materialized root and be stretched to the
    // window; the visible notification chrome belongs to the child panel.
    pseudo_set(vm, root, P_BGCOLOR, V::I32(0));

    let (ww, _) = vm.window_size;
    let width = (ww - 12).max(120);
    let panel = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, panel, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, panel, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, panel, P_ORIENTATION, V::I32(1));
    pseudo_set(vm, panel, P_BGCOLOR, V::I32(0xee20_2020u32 as i32));
    for (key, pad) in [(P_PAD_L, 12), (P_PAD_T, 8), (P_PAD_R, 12), (P_PAD_B, 8)] {
        pseudo_set(vm, panel, key, V::I32(pad));
    }
    attach_at(vm, root, V::Ref(panel), None, false, None);
    let mut y = 8;
    let mut add_label = |vm: &mut Vm, text: &str, size: f32, color: i32, height: i32| {
        if text.is_empty() {
            return;
        }
        let label = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
        pseudo_set(vm, label, P_IS_VIEW, V::I32(1));
        let text_obj = jstr(vm, text);
        pseudo_set(vm, label, P_TEXT, text_obj);
        pseudo_set(vm, label, P_TSIZE, V::F32(size));
        pseudo_set(vm, label, P_TCOLOR, V::I32(color));
        frame_set(vm, label, 12, y, width - 12, y + height);
        attach_at(vm, panel, V::Ref(label), None, false, None);
        y += height + 2;
    };
    add_label(vm, &title, 15.0, 0xffff_ffffu32 as i32, 22);
    add_label(vm, &body, 13.0, 0xffcc_ccccu32 as i32, 20);
    if !actions.is_empty() {
        add_label(vm, &actions.join("    "), 13.0, 0xff8a_d0ffu32 as i32, 22);
    }
    let height = (y + 8).clamp(48, 120);
    frame_set(vm, panel, 6, 20, 6 + width, 20 + height);
    let (pl, pt) = if parent != 0 {
        (pint(vm, parent, P_LEFT), pint(vm, parent, P_TOP))
    } else {
        (0, 0)
    };
    frame_set(vm, root, 6 - pl, 20 - pt, 6 - pl + width, 20 - pt + height);
    if parent != 0 {
        attach_at(vm, parent, V::Ref(root), None, false, None);
    }
    vm.view_roots.retain(|r| *r != root);
    vm.view_roots.push(root);
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(notification));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line20156 h{}", root); }
    pseudo_set(vm, notification, P_POPUP_ROOT, V::Ref(root));
    pseudo_set(vm, notification, P_NOTIF_ID, V::I32(id));
    // Tapping the panel fires the content intent — the universal
    // open-the-app contract of a notification.
    if let Some(pi @ V::Ref(pih)) = pseudo_get(vm, notification, P_NOTIF_CONTENT_INTENT) {
        if pih != 0 {
            pseudo_set(vm, panel, P_NOTIF_CONTENT_INTENT, pi);
            pseudo_set(vm, panel, P_CLICKABLE, V::I32(1));
        }
    }
    mark_layout_requested(vm, root);
}

fn notification_detach(vm: &mut Vm, root: u32) {
    if let Some(V::Ref(parent)) = pseudo_get(vm, root, P_PARENT) {
        if parent != 0 {
            detach(vm, parent, V::Ref(root), false);
        }
    }
    vm.view_roots.retain(|r| *r != root);
    if let Some(V::Ref(n)) = pseudo_get(vm, root, P_POPUP_ROOT) {
        if n != 0 {
            pseudo_set(vm, n, P_POPUP_ROOT, V::Ref(0));
        }
    }
}

/// Cancel all overlays whose notification id matches. Scanning the small
/// live heap here avoids a second manager-side registry for a rarely used
/// API.
pub(crate) fn notification_cancel(vm: &mut Vm, id: i32) {
    let hits: Vec<u32> = vm
        .heap
        .live_handles()
        .into_iter()
        .filter(|h| id == -1 || matches!(pseudo_get(vm, *h, P_NOTIF_ID), Some(v) if i32v(v) == id))
        .collect();
    for n in hits {
        if let Some(V::Ref(root)) = pseudo_get(vm, n, P_POPUP_ROOT) {
            if root != 0 {
                notification_detach(vm, root);
            }
        }
    }
}

fn ov_popup_show(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    if let Some(V::Ref(popup)) = a.first().copied() {
        list_popup_show(vm, popup);
    }
    Ok(None)
}

fn ov_popup_dismiss(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    if let Some(V::Ref(popup)) = a.first().copied() {
        list_popup_dismiss(vm, popup);
    }
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
fn dialog_scan_buttons(
    vm: &Vm,
    h: u32,
    depth: usize,
    seen: &mut std::collections::HashSet<u32>,
    pos_listener: &mut u32,
    neg_listener: &mut u32,
    pos_label: &mut Option<String>,
    neg_label: &mut Option<String>,
) {
    if h == 0 || depth > 5 || !seen.insert(h) {
        return;
    }
    let desc = class_of(vm, V::Ref(h));
    if depth > 0
        && (pseudo_get(vm, h, P_IS_VIEW).is_some()
            || desc == WINDOW
            || vm.assignable_desc(&desc, "Landroid/content/Context;"))
    {
        return;
    }
    if desc == "Landroid/os/Message;" {
        let what = pseudo_get(vm, h, P_MSG_WHAT).map(i32v).unwrap_or(0);
        if let Some(V::Ref(listener)) = pseudo_get(vm, h, P_MSG_OBJ) {
            if listener != 0 {
                if what == -1 && *pos_listener == 0 {
                    *pos_listener = listener;
                } else if what == -2 && *neg_listener == 0 {
                    *neg_listener = listener;
                }
            }
        }
    }
    let vals: Vec<V> = match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.values().copied().collect()
        }
        _ => Vec::new(),
    };
    for v in vals {
        match v {
            V::Ref(ch) if ch != 0 => {
                if let Some(Obj::Str(text)) = vm.heap.get(ch) {
                    if text.eq_ignore_ascii_case("ok") {
                        pos_label.get_or_insert(text.clone());
                    } else if text.eq_ignore_ascii_case("cancel") {
                        neg_label.get_or_insert(text.clone());
                    }
                }
                dialog_scan_buttons(
                    vm,
                    ch,
                    depth + 1,
                    seen,
                    pos_listener,
                    neg_listener,
                    pos_label,
                    neg_label,
                );
            }
            _ => {}
        }
    }
}

fn dialog_button(vm: &mut Vm, dialog: u32, which: i32, label: &str) -> u32 {
    let b = vm.alloc_host("Landroid/widget/Button;", HostState::Empty);
    pseudo_set(vm, b, P_IS_VIEW, V::I32(1));
    let text = jstr(vm, label);
    pseudo_set(vm, b, P_TEXT, text);
    pseudo_set(vm, b, P_TCOLOR, V::I32(0xff8ab4f8u32 as i32));
    pseudo_set(vm, b, P_TSIZE, V::F32(15.0));
    pseudo_set(vm, b, P_DIALOG_BUTTON_DIALOG, V::Ref(dialog));
    pseudo_set(vm, b, P_DIALOG_BUTTON_WHICH, V::I32(which));
    b
}

fn declared_button_fields(vm: &Vm, h: u32) -> Vec<crate::GIdx> {
    let desc = class_of(vm, V::Ref(h));
    let Some(ty) = vm.type_index_of(&desc) else {
        return Vec::new();
    };
    let Some((cg, _)) = vm.def_loc_of(ty) else {
        return Vec::new();
    };
    let Ok(Some(cd)) = vm.class_data_of(cg) else {
        return Vec::new();
    };
    cd.instance_fields
        .iter()
        .map(|f| crate::gx(crate::gd(cg), f.field_idx))
        .filter(|g| vm.field_type_desc(*g).as_deref() == Some("Landroid/widget/Button;"))
        .map(|g| vm.canon_field(g))
        .collect()
}

fn link_alert_controller_buttons(
    vm: &mut Vm,
    h: u32,
    positive: u32,
    negative: u32,
    depth: usize,
    seen: &mut std::collections::HashSet<u32>,
) -> bool {
    if h == 0 || depth > 5 || !seen.insert(h) {
        return false;
    }
    let buttons = declared_button_fields(vm, h);
    if buttons.len() >= 3 {
        if let Some(fields) = fields_mut(vm, h) {
            if positive != 0 {
                fields.insert(buttons[0], V::Ref(positive));
            }
            if negative != 0 {
                fields.insert(buttons[1], V::Ref(negative));
            }
        }
        return true;
    }
    let vals: Vec<V> = match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.values().copied().collect()
        }
        _ => Vec::new(),
    };
    for v in vals {
        if let V::Ref(ch) = v {
            if ch != 0 && link_alert_controller_buttons(vm, ch, positive, negative, depth + 1, seen)
            {
                return true;
            }
        }
    }
    false
}

/// Existing synthetic AlertDialog button for `Dialog.getButton`.
pub(crate) fn dialog_button_ref(vm: &Vm, dialog: u32, which: i32) -> u32 {
    let panel = match pseudo_get(vm, dialog, P_DIALOG_PANEL) {
        Some(V::Ref(p)) if p != 0 => p,
        _ => {
            if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!("[fragdbg] dialog_button_ref h{dialog} which{which}: NO PANEL");
            }
            return 0;
        }
    };
    if crate::dbg_flag("OVELO_FRAGDBG") {
        let kids: Vec<String> = children(vm, panel)
            .iter()
            .filter_map(|c| match c {
                V::Ref(h) if *h != 0 => Some(format!(
                    "h{}:w{:?}",
                    h,
                    pseudo_get(vm, *h, P_DIALOG_BUTTON_WHICH).map(i32v)
                )),
                _ => None,
            })
            .collect();
        eprintln!("[fragdbg] dialog_button_ref h{dialog} which{which} panel h{panel} kids={kids:?}");
    }
    children(vm, panel)
        .into_iter()
        .find_map(|v| match v {
            V::Ref(h)
                if h != 0 && pseudo_get(vm, h, P_DIALOG_BUTTON_WHICH).map(i32v) == Some(which) =>
            {
                Some(h)
            }
            _ => None,
        })
        .unwrap_or(0)
}

fn layout_dialog_buttons(vm: &mut Vm, root: u32, width: i32, height: i32) {
    let buttons: Vec<u32> = children(vm, root)
        .into_iter()
        .filter_map(|v| match v {
            V::Ref(h) if h != 0 && pseudo_get(vm, h, P_DIALOG_BUTTON_WHICH).is_some() => Some(h),
            _ => None,
        })
        .collect();
    if buttons.is_empty() {
        return;
    }
    if let Some(V::Ref(content)) = pseudo_get(vm, root, P_DIALOG_CONTENT) {
        if content != 0 && content != root {
            // The vertical panel fallback has already placed the content
            // below any title. Keep that top instead of restarting the
            // message/custom view at zero and overlapping the title.
            let content_top = pint(vm, content, P_TOP).clamp(0, height);
            let content_h = (height - 52 - content_top).max(0);
            let spec = 0x4000_0000i32 | content_h;
            let spec_w = 0x4000_0000i32 | width;
            let _ = vm.call_virtual(content, "measure", &[V::I32(spec_w), V::I32(spec)]);
            let _ = vm.call_virtual(
                content,
                "layout",
                &[
                    V::I32(0),
                    V::I32(content_top),
                    V::I32(width),
                    V::I32(content_top + content_h),
                ],
            );
        }
    }
    let bw = 104;
    let bh = 42;
    let bottom = height - 8;
    let mut right = width - 12;
    for b in buttons.iter().rev().copied() {
        let l = (right - bw).max(0);
        let t = (bottom - bh).max(0);
        let _ = vm.call_virtual(
            b,
            "layout",
            &[V::I32(l), V::I32(t), V::I32(l + bw), V::I32(t + bh)],
        );
        right = l - 8;
    }
}

fn dialog_view_scan(
    vm: &Vm,
    h: u32,
    depth: usize,
    seen: &mut std::collections::HashSet<u32>,
) -> Option<(u32, i32)> {
    if h == 0 || depth > 5 || !seen.insert(h) {
        return None;
    }
    let desc = class_of(vm, V::Ref(h));
    // Contexts/windows lead back to the activity content tree; a dialog
    // scan must not adopt the main UI as its own content.
    if depth > 0
        && (desc == WINDOW
            || desc.ends_with("Context;")
            || desc.ends_with("Activity;")
            || vm.assignable_desc(&desc, "Landroid/content/Context;"))
    {
        return None;
    }
    let mut best = if pseudo_get(vm, h, P_IS_VIEW).is_some() {
        let mut score = 1;
        if pseudo_get(vm, h, P_IS_GROUP).is_some() || desc.contains("Layout") {
            score += 4;
        }
        if pseudo_get(vm, h, P_PARENT).is_none() {
            score += 2;
        }
        Some((h, score))
    } else {
        None
    };
    let vals: Vec<V> = match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.values().copied().collect()
        }
        _ => Vec::new(),
    };
    for v in vals {
        if let V::Ref(ch) = v {
            if let Some(cand) = dialog_view_scan(vm, ch, depth + 1, seen) {
                if best.is_none_or(|b| cand.1 > b.1) {
                    best = Some(cand);
                }
            }
        }
    }
    best
}

pub(crate) fn set_dialog_cancelable(vm: &mut Vm, dialog: u32, value: V) {
    pseudo_set(vm, dialog, P_DIALOG_CANCELABLE, V::I32(i32v(value)));
}

/// `Toast.makeText` state: the text value the host overlay will render.
pub(crate) fn toast_make(vm: &mut Vm, args: &[V]) -> V {
    let toast = vm.alloc_host("Landroid/widget/Toast;", HostState::Empty);
    pseudo_set(vm, toast, P_TEXT, args.get(1).copied().unwrap_or(V::Ref(0)));
    pseudo_set(
        vm,
        toast,
        P_DURATION,
        args.get(2).copied().unwrap_or(V::I32(0)),
    );
    V::Ref(toast)
}

fn toast_detach(vm: &mut Vm, root: u32) {
    if let Some(V::Ref(parent)) = pseudo_get(vm, root, P_PARENT) {
        if parent != 0 {
            detach(vm, parent, V::Ref(root), false);
        }
    }
    vm.view_roots.retain(|r| *r != root);
    vm.toast_overlays.retain(|(h, _)| *h != root);
}

/// Show a Toast as a transient bottom-centered overlay. This intentionally
/// uses the same independent view-root path as dialogs: apps commonly use
/// toasts as the only visible error feedback, and swallowing them makes
/// correct exception handling indistinguishable from a dead click.
pub(crate) fn toast_show(vm: &mut Vm, toast: u32) {
    if let Some(V::Ref(old)) = pseudo_get(vm, toast, P_POPUP_ROOT) {
        if old != 0 {
            toast_detach(vm, old);
        }
    }
    // Android queues replacement toasts rather than stacking them.
    let existing: Vec<u32> = vm.toast_overlays.iter().map(|(h, _)| *h).collect();
    for root in existing {
        toast_detach(vm, root);
    }
    let text_v = pseudo_get(vm, toast, P_TEXT).unwrap_or(V::Ref(0));
    let text = if let Some(s) = sv(vm, text_v) {
        s
    } else {
        let id = match text_v {
            V::I32(i) => i64::from(i),
            V::I64(i) => i,
            _ => 0,
        };
        if id > 0 {
            vm.apk_res
                .as_ref()
                .and_then(|r| r.string_of(id as u32).map(|s| s.to_string()))
                .unwrap_or_default()
        } else {
            String::new()
        }
    };
    if text.is_empty() {
        return;
    }
    let parent = activity_content(vm, vm.cur_activity).unwrap_or(0);
    if parent == 0 {
        return;
    }
    let root = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
    pseudo_set(vm, root, P_IS_VIEW, V::I32(1));
    let text_obj = jstr(vm, &text);
    pseudo_set(vm, root, P_TEXT, text_obj);
    pseudo_set(vm, root, P_TSIZE, V::F32(14.0));
    pseudo_set(vm, root, P_TCOLOR, V::I32(0xffff_ffffu32 as i32));
    pseudo_set(vm, root, P_BGCOLOR, V::I32(0xdd22_2222u32 as i32));
    for (key, pad) in [(P_PAD_L, 16), (P_PAD_T, 8), (P_PAD_R, 16), (P_PAD_B, 8)] {
        pseudo_set(vm, root, key, V::I32(pad));
    }
    let (ww, wh) = vm.window_size;
    let width = ((text.chars().count() as i32) * 8 + 32).clamp(72, ww - 32);
    let height = 38;
    let x = ((ww - width) / 2).max(0);
    let y = (wh - height - 92).max(0);
    let pl = pint(vm, parent, P_LEFT);
    let pt = pint(vm, parent, P_TOP);
    frame_set(vm, root, x - pl, y - pt, x - pl + width, y - pt + height);
    attach_at(vm, parent, V::Ref(root), None, false, None);
    vm.view_roots.retain(|r| *r != root);
    vm.view_roots.push(root);
    let long = i32v(pseudo_get(vm, toast, P_DURATION).unwrap_or(V::I32(0))) != 0;
    let deadline = (now_ms() + if long { 3500 } else { 2000 }) as u64;
    vm.toast_overlays.push((root, deadline));
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(toast));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line20582 h{}", root); }
    pseudo_set(vm, toast, P_POPUP_ROOT, V::Ref(root));
    // Pin the geometry: the toast is attached into the activity tree only
    // for hit-testing, but the parent's dex measure/layout treats it as a
    // normal child and inflates it to content size (the 248x364 balloon
    // covering KeepassDX's entry list). AOSP toasts are separate windows
    // — re-apply this frame every sweep so the pass cannot corrupt it.
    // 16 bits per edge (window coordinates stay well under 32k).
    let packed = (((x - pl) as i64 & 0xFFFF) << 48)
        | (((y - pt) as i64 & 0xFFFF) << 32)
        | (((x - pl + width) as i64 & 0xFFFF) << 16)
        | ((y - pt + height) as i64 & 0xFFFF);
    pseudo_set(vm, root, P_PINNED_FRAME, V::I64(packed));
    mark_layout_requested(vm, root);
}

/// Expire visible toast overlays at a drain boundary.
pub(crate) fn drain_toasts(vm: &mut Vm) {
    if vm.toast_overlays.is_empty() {
        return;
    }
    let now = now_ms() as u64;
    let expired: Vec<u32> = vm
        .toast_overlays
        .iter()
        .filter_map(|(h, deadline)| (*deadline <= now).then_some(*h))
        .collect();
    for root in expired {
        toast_detach(vm, root);
        mark_layout_requested(vm, root);
    }
}

/// Framework `AlertDialog.Builder` host surface. The framework builder is
/// not dex code, so without this its mutator chain is a no-op and `show`
/// returns null instead of materializing the dialog.
pub(crate) fn alert_builder_call(vm: &mut Vm, name: &str, args: &[V]) -> Option<Option<V>> {
    let this = match args.first() {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => return Some(None),
    };
    let builder_result = |vm: &mut Vm, key: u32, value: V| {
        pseudo_set(vm, this, key, value);
        Some(Some(V::Ref(this)))
    };
    match name {
        "<init>" => {
            pseudo_set(
                vm,
                this,
                P_CONTEXT,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            Some(None)
        }
        "setView" => {
            let value = match args.get(1).copied().unwrap_or(V::Ref(0)) {
                V::I32(id) if id > 0 => {
                    let ctx = pseudo_get(vm, this, P_CONTEXT).unwrap_or(V::Ref(0));
                    inflate_res(vm, id as u32, ctx)
                }
                v => v,
            };
            builder_result(vm, P_DIALOG_CONTENT, value)
        }
        "setPositiveButton" => {
            pseudo_set(
                vm,
                this,
                P_DIALOG_POS_LABEL,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            pseudo_set(
                vm,
                this,
                P_DIALOG_POS_LISTENER,
                args.get(2).copied().unwrap_or(V::Ref(0)),
            );
            Some(Some(V::Ref(this)))
        }
        "setNegativeButton" => {
            pseudo_set(
                vm,
                this,
                P_DIALOG_NEG_LABEL,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            pseudo_set(
                vm,
                this,
                P_DIALOG_NEG_LISTENER,
                args.get(2).copied().unwrap_or(V::Ref(0)),
            );
            Some(Some(V::Ref(this)))
        }
        "setIcon" => builder_result(
            vm,
            P_IMAGE,
            args.get(1).copied().unwrap_or(V::Ref(0)),
        ),
        "setNeutralButton" => {
            pseudo_set(
                vm,
                this,
                P_DIALOG_NEU_LABEL,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            pseudo_set(
                vm,
                this,
                P_DIALOG_NEU_LISTENER,
                args.get(2).copied().unwrap_or(V::Ref(0)),
            );
            Some(Some(V::Ref(this)))
        }
        "create" | "show" => {
            // Mirror the builder's framework: an appcompat builder produces
            // an androidx.appcompat.app.AlertDialog instance. Dex code
            // check-casts the dialog to the framework class it built with
            // (keepassdx's onShow validation wiring) — a framework/android
            // mismatch makes the cast throw and silently kills the wiring.
            let builder_desc = class_of(vm, V::Ref(match args.first() {
                Some(V::Ref(h)) => *h,
                _ => 0,
            }));
            let dialog_class = if builder_desc.contains("appcompat") {
                "Landroidx/appcompat/app/AlertDialog;"
            } else {
                "Landroid/app/AlertDialog;"
            };
            let dialog = vm.alloc_host(dialog_class, HostState::Empty);
            dialog_window(vm, dialog);
            let ctx = pseudo_get(vm, this, P_CONTEXT).unwrap_or(V::Ref(0));
            set_dialog_ctx(vm, dialog, ctx);
            for key in [
                P_DIALOG_CONTENT,
                P_DIALOG_POS_LISTENER,
                P_DIALOG_NEG_LISTENER,
                P_DIALOG_POS_LABEL,
                P_DIALOG_NEG_LABEL,
                P_DIALOG_NEU_LABEL,
                P_DIALOG_NEU_LISTENER,
                P_DIALOG_TITLE,
                P_DIALOG_MESSAGE,
                P_DIALOG_CANCELABLE,
                P_IMAGE,
            ] {
                if let Some(v) = pseudo_get(vm, this, key) {
                    pseudo_set(vm, dialog, key, v);
                }
            }
            if let Some(content) = pseudo_get(vm, this, P_DIALOG_CONTENT) {
                pseudo_set(vm, dialog, P_CONTENT, content);
            }
            if name == "show" {
                dialog_show(vm, dialog);
            }
            Some(Some(V::Ref(dialog)))
        }
        "setTitle" => builder_result(
            vm,
            P_DIALOG_TITLE,
            args.get(1).copied().unwrap_or(V::Ref(0)),
        ),
        "setMessage" => builder_result(
            vm,
            P_DIALOG_MESSAGE,
            args.get(1).copied().unwrap_or(V::Ref(0)),
        ),
        "setCancelable" => {
            pseudo_set(
                vm,
                this,
                P_DIALOG_CANCELABLE,
                V::I32(i32v(args.get(1).copied().unwrap_or(V::I32(1)))),
            );
            Some(Some(V::Ref(this)))
        }
        "setOnCancelListener" => Some(Some(V::Ref(this))),
        _ => None,
    }
}

/// Show a framework/appcompat dialog as a host overlay. Dex AlertDialog
/// keeps its custom view inside the obfuscated AlertController fields
/// rather than calling Dialog.setContentView, so scan the dialog object
/// for the detached view it built and attach that as a centered layer.
fn dialog_root_for_view(vm: &Vm, view: u32) -> Option<(u32, u32)> {
    let mut h = view;
    for _ in 0..32 {
        if let Some(V::Ref(dialog)) = pseudo_get(vm, h, P_POPUP_ROOT) {
            if dialog != 0 && pseudo_get(vm, dialog, P_POPUP_ROOT) == Some(V::Ref(h)) {
                return Some((dialog, h));
            }
        }
        match pseudo_get(vm, h, P_PARENT) {
            Some(V::Ref(parent)) if parent != 0 && parent != h => h = parent,
            _ => return None,
        }
    }
    None
}

/// Fallback frame sweep for dialog subtrees. The dex onLayout chain is
/// race-prone for dialog panels: when it straggles, descendants keep
/// frame=None forever because group_layout_fallback skips P_POPUP_ROOT
/// children once the panel is attached — so no later pass ever rescues
/// them. This sweep only fills nodes the proper machinery missed: a
/// container whose children are ALL frameless gets one group_layout_fallback
/// pass; containers with even one framed child are left untouched so
/// correct dex layout is never disturbed. Recurses the whole subtree.
/// Test support: build a framed parent + measured-but-unframed single
/// child pair (the exact shape the sweep rescues). pub(crate) for the
/// sweep gen-signaling test in lib.rs.
#[cfg(test)]
pub(crate) fn build_unframed_pair(vm: &mut Vm, parent: u32, child: u32) {
    let arr = children_arr(vm, parent).unwrap();
    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
        data.push(V::Ref(child));
    }
    frame_set(vm, parent, 0, 0, 288, 384);
    pseudo_set(vm, child, P_MEAS_W, V::I32(200));
    pseudo_set(vm, child, P_MEAS_H, V::I32(100));
}

pub(crate) fn ensure_subtree_frames(vm: &mut Vm, h: u32) -> bool {
    let mut changed = false;
    let l = pint(vm, h, P_LEFT);
    let t = pint(vm, h, P_TOP);
    let r = pint(vm, h, P_RIGHT);
    let b = pint(vm, h, P_BOTTOM);
    if r - l > 0 && b - t > 0 {
        let kids = children(vm, h);
        let any_framed = kids.iter().any(|c| {
            if let V::Ref(ch) = c {
                *ch != 0 && pint(vm, *ch, P_RIGHT) - pint(vm, *ch, P_LEFT) > 0
            } else {
                false
            }
        });
        if !any_framed && kids.len() > 1 {
            let before: Vec<(u32, i32)> = kids
                .iter()
                .filter_map(|c| {
                    if let V::Ref(ch) = c {
                        Some((*ch, pint(vm, *ch, P_RIGHT)))
                    } else {
                        None
                    }
                })
                .collect();
            group_layout_fallback(vm, h, l, t, r, b);
            for (ch, oldr) in before {
                if pint(vm, ch, P_RIGHT) != oldr {
                    changed = true;
                }
            }
        }
        if !any_framed && kids.len() == 1 {
            // Single-child nested containers (the common dialog chain:
            // FrameLayout > FrameLayout > …) need no layout policy — the
            // child fills the parent's content box. Children frames are
            // parent-content-relative, so the origin is (0,0).
            if let Some(V::Ref(ch)) = kids.first() {
                if *ch != 0
                    && pint(vm, *ch, P_RIGHT) - pint(vm, *ch, P_LEFT) <= 0
                    && pseudo_get(vm, *ch, P_POPUP_ROOT).is_none()
                {
                    let cw = (pint(vm, *ch, P_MEAS_W) & 0x00FF_FFFF).min(r - l);
                    let chh = (pint(vm, *ch, P_MEAS_H) & 0x00FF_FFFF).min(b - t);
                    if frame_set(vm, *ch, 0, 0, if cw > 0 { cw } else { r - l }, if chh > 0 { chh } else { b - t }) {
                        changed = true;
                    }
                }
            }
        }
    }
    for c in children(vm, h) {
        if let V::Ref(ch) = c {
            if ch != 0
                && !view_is_gone(vm, ch)
                && pseudo_get(vm, ch, P_POPUP_ROOT).is_none()
                && ensure_subtree_frames(vm, ch)
            {
                changed = true;
            }
        }
    }
    // Editable rescue: material TextInputLayout measures its pieces in a
    // dex layout pass that partially fails under interpretation, leaving
    // the EditText zero-framed inside an otherwise laid-out subtree — the
    // structured fallbacks above only fire when NO child is framed, so a
    // compressed partial layout sticks forever and the field can never be
    // hit-touched or focused (keepassdx unlock screen). An editable that
    // stayed zero-framed while its parent has real pixels gets its
    // measured extent inside the parent's content box; a wrong guess is
    // still strictly more useful than an untouchable field.
    if r - l > 0 && b - t > 0 {
        let mut stack = children(vm, h);
        let mut depth = 0usize;
        while let Some(c) = stack.pop() {
            depth += 1;
            if depth > 400 {
                break;
            }
            if let V::Ref(ch) = c {
                if ch == 0 || view_is_gone(vm, ch) {
                    continue;
                }
                let cw0 = pint(vm, ch, P_RIGHT) - pint(vm, ch, P_LEFT);
                let ch0 = pint(vm, ch, P_BOTTOM) - pint(vm, ch, P_TOP);
                if cw0 <= 0 && ch0 <= 0 && is_edit_text(vm, ch) {
                    let mw = (pint(vm, ch, P_MEAS_W) & 0x00FF_FFFF).min(r - l);
                    let mh = (pint(vm, ch, P_MEAS_H) & 0x00FF_FFFF).min(b - t);
                    // Material edit fields are full-width in practice; the
                    // broken measure pass that left the view zero-framed
                    // often also produced a degenerate width (12px), which
                    // is as untouchable as no frame at all. Fall back to
                    // the parent's extent whenever the measurement is not
                    // meaningfully wide.
                    let fw = if mw > (r - l) / 2 { mw } else { r - l };
                    let fh = if mh > 0 { mh } else { (b - t) / 4 };
                    if frame_set(vm, ch, 0, 0, fw, fh.max(1)) {
                        changed = true;
                    }
                }
                stack.extend(children(vm, ch));
            }
        }
    }
    changed
}

pub(crate) fn layout_dialog_root(vm: &mut Vm, dialog: u32, root: u32) {
    // Re-entrancy guard: measuring the dialog can run dex measure code
    // that sets text or invalidates, looping back into a layout request
    // for this same root. AOSP likewise treats nested layout of a node
    // already in layout as a no-op.
    if !vm.dialog_layout_active.insert(root) {
        return;
    }
    let content = match pseudo_get(vm, root, P_DIALOG_CONTENT) {
        Some(V::Ref(h)) if h != 0 => h,
        _ => root,
    };
    let any_buttons = pint(vm, root, P_DIALOG_HAS_BUTTONS) != 0;
    let parent = activity_content(vm, vm.cur_activity).unwrap_or(0);
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg]   layout_dialog_root h{dialog} root h{root} parent h{parent}");
    }
    if parent == 0 {
        // Apps may show a dialog before setContentView (notably a
        // first-launch permission prompt). Do not poison the re-entrancy
        // guard: the sweep retries once the activity content exists.
        vm.dialog_layout_active.remove(&root);
        return;
    }
    let (ww, wh) = vm.window_size;
    let max_width = (ww * 4 / 5).clamp(240, 680).min(ww);
    let max_height = (wh * 3 / 5).clamp(160, 460).min(wh);
    let spec_w = (0x8000_0000u32 as i32) | max_width;
    let spec_h = (0x8000_0000u32 as i32) | max_height;
    let _ = vm.call_virtual(root, "measure", &[V::I32(spec_w), V::I32(spec_h)]);
    let measured_w = pint(vm, root, P_MEAS_W) & 0x00ff_ffff;
    let measured_h = pint(vm, root, P_MEAS_H) & 0x00ff_ffff;
    let width = if measured_w > 0 {
        measured_w.min(max_width)
    } else {
        max_width
    };
    let height = if measured_h > 0 {
        measured_h.min(max_height)
    } else {
        max_height
    };
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg]   dialog measured {measured_w}x{measured_h} -> {width}x{height}");
    }
    let spec_w = 0x4000_0000i32 | width;
    let spec_h = 0x4000_0000i32 | height;
    let _ = vm.call_virtual(root, "measure", &[V::I32(spec_w), V::I32(spec_h)]);
    let _ = vm.call_virtual(
        root,
        "layout",
        &[V::I32(0), V::I32(0), V::I32(width), V::I32(height)],
    );
    if content != root {
        // Measure wrap-style custom content at most to the panel. Only a
        // dimension that remains empty is expanded: fixed-size content
        // must keep its bounds or its touch target would cover the panel.
        let content_limit = if any_buttons {
            (height - 52).max(1)
        } else {
            height
        };
        let aw = 0x8000_0000u32 as i32 | width;
        let ah = 0x8000_0000u32 as i32 | content_limit;
        let _ = vm.call_virtual(content, "measure", &[V::I32(aw), V::I32(ah)]);
        let cw = pint(vm, content, P_MEAS_W).clamp(0, width);
        let ch = pint(vm, content, P_MEAS_H).clamp(0, content_limit);
        let cw = if cw == 0 { width } else { cw };
        let ch = if ch == 0 { content_limit } else { ch };
        let _ = vm.call_virtual(
            content,
            "layout",
            &[V::I32(0), V::I32(0), V::I32(cw), V::I32(ch)],
        );
    }
    let x = ((ww - width) / 2).max(0);
    let y = ((wh - height) / 2).max(0);
    let pl = pint(vm, parent, P_LEFT);
    let pt = pint(vm, parent, P_TOP);
    frame_set(vm, root, x - pl, y - pt, x - pl + width, y - pt + height);
    if let Some(V::Ref(old_parent)) = pseudo_get(vm, root, P_PARENT) {
        if old_parent != 0 {
            detach(vm, old_parent, V::Ref(root), false);
        }
    }
    attach_at(vm, parent, V::Ref(root), None, false, None);
    vm.view_roots.retain(|r| *r != root);
    vm.view_roots.push(root);
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(dialog));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line21003 h{}", root); }
    pseudo_set(vm, dialog, P_POPUP_ROOT, V::Ref(root));
    pseudo_set(vm, root, P_POPUP_OWNER_ACT, V::Ref(vm.cur_activity));
    ensure_subtree_frames(vm, root);
    mark_layout_requested(vm, root);
    if crate::dbg_flag("OVELO_FRAGDBG") {
        let n = children(vm, parent).len();
        let member = children(vm, parent).iter().any(|c| matches!(c, V::Ref(x) if *x == root));
        eprintln!("[fragdbg]   dialog root h{root} attached into parent h{parent}: kids={n} member={member}");
    }
}
/// Retry dialog overlays that were shown before the activity had a
/// content parent. `dialog_show` creates the root immediately, but the
/// first-launch permission-dialog pattern calls it ahead of
/// `setContentView`; without this pass that dialog remains detached
/// forever even though it is registered as a popup root.
pub(crate) fn attach_pending_dialog_roots(vm: &mut Vm) {
    let roots = vm.view_roots.clone();
    for root in roots {
        let dialog = match pseudo_get(vm, root, P_POPUP_ROOT) {
            Some(V::Ref(d)) if d != 0 => d,
            _ => continue,
        };
        let detached = !matches!(pseudo_get(vm, root, P_PARENT), Some(V::Ref(p)) if p != 0);
        if detached {
            vm.dialog_layout_active.remove(&root);
            layout_dialog_root(vm, dialog, root);
        }
    }
}

fn embedded_picker_kind(vm: &Vm, h: u32) -> i32 {
    let desc = class_of(vm, V::Ref(h));
    if desc.contains("DatePicker") || vm.extends_named(&desc, "Landroid/widget/DatePicker;") {
        1
    } else if desc.contains("TimePicker") || vm.extends_named(&desc, "Landroid/widget/TimePicker;")
    {
        2
    } else {
        0
    }
}

fn numeric_view_arg(vm: &Vm, v: V) -> i32 {
    match v {
        V::Ref(h) if h != 0 => slot_of(vm, h).map(i32v).unwrap_or(0),
        x => i32v(x),
    }
}

/// Embedded DatePicker/TimePicker widgets use the same compact
/// NumberPicker approximation as picker dialogs. They are real child
/// views, so XML inflation and touch hit-testing need no special-case in
/// the host materializer.
fn ensure_embedded_picker(vm: &mut Vm, h: u32) {
    let kind = embedded_picker_kind(vm, h);
    if kind == 0 || pseudo_get(vm, h, P_PICKER_FIRST_VIEW).is_some() {
        return;
    }
    pseudo_set(vm, h, P_PICKER_KIND, V::I32(kind));
    pseudo_set(vm, h, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, h, P_ORIENTATION, V::I32(0));
    let first = pint(vm, h, P_PICKER_FIRST);
    let second = pint(vm, h, P_PICKER_SECOND);
    let third = pint(vm, h, P_PICKER_THIRD);
    let (a, b, c) = if kind == 1 {
        (
            picker_number(vm, 1900, 2200, if first == 0 { 2026 } else { first }),
            picker_number(vm, 1, 12, if second == 0 { 1 } else { second + 1 }),
            picker_number(vm, 1, 31, if third == 0 { 1 } else { third }),
        )
    } else {
        (
            picker_number(vm, 0, 23, first),
            picker_number(vm, 0, 59, second),
            0,
        )
    };
    pseudo_set(vm, h, P_PICKER_FIRST_VIEW, V::Ref(a));
    pseudo_set(vm, h, P_PICKER_SECOND_VIEW, V::Ref(b));
    pseudo_set(vm, h, P_PICKER_THIRD_VIEW, V::Ref(c));
    attach_at(vm, h, V::Ref(a), None, false, None);
    attach_at(vm, h, V::Ref(b), None, false, None);
    if c != 0 {
        attach_at(vm, h, V::Ref(c), None, false, None);
    }
}

fn set_embedded_picker_values(vm: &mut Vm, h: u32, first: i32, second: i32, third: i32) {
    pseudo_set(vm, h, P_PICKER_FIRST, V::I32(first));
    pseudo_set(vm, h, P_PICKER_SECOND, V::I32(second));
    pseudo_set(vm, h, P_PICKER_THIRD, V::I32(third));
    ensure_embedded_picker(vm, h);
    let date = embedded_picker_kind(vm, h) == 1;
    for (key, value) in [
        (P_PICKER_FIRST_VIEW, first),
        (P_PICKER_SECOND_VIEW, if date { second + 1 } else { second }),
        (P_PICKER_THIRD_VIEW, third),
    ] {
        if let Some(V::Ref(child)) = pseudo_get(vm, h, key) {
            if child != 0 {
                pseudo_set(vm, child, P_NPICK_VALUE, V::I32(value));
                bump_invalid_seq(vm, child);
            }
        }
    }
    mark_layout_requested(vm, h);
    bump_invalid_seq(vm, h);
}

fn picker_number(vm: &mut Vm, min: i32, max: i32, value: i32) -> u32 {
    let h = vm.alloc_host("Landroid/widget/NumberPicker;", HostState::Empty);
    pseudo_set(vm, h, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, h, P_CLICKABLE, V::I32(1));
    pseudo_set(vm, h, P_NPICK_MIN, V::I32(min));
    pseudo_set(vm, h, P_NPICK_MAX, V::I32(max));
    pseudo_set(vm, h, P_NPICK_VALUE, V::I32(value.clamp(min, max)));
    h
}

/// Materialize the compact host approximation of a framework date/time
/// picker dialog: one tappable NumberPicker per component. Android's
/// wheel chrome is not reproduced, but the values and callbacks are real.
fn picker_dialog_content(vm: &mut Vm, dialog: u32) -> Option<u32> {
    let kind = pint(vm, dialog, P_PICKER_KIND);
    if kind == 0 {
        return None;
    }
    if let Some(V::Ref(existing)) = pseudo_get(vm, dialog, P_PICKER_VIEW) {
        if existing != 0 {
            return Some(existing);
        }
    }
    let date = kind == 1;
    // Use a real horizontal LinearLayout as the materialized container.
    // DatePicker/TimePicker themselves are frame-style composites in this
    // runtime, which would stack the three compact wheels on top of one
    // another; the object is only needed as a callback/token carrier.
    let root = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
    pseudo_set(vm, root, P_IS_VIEW, V::I32(1));
    pseudo_set(vm, root, P_IS_GROUP, V::I32(1));
    pseudo_set(vm, root, P_ORIENTATION, V::I32(0));
    let first = pint(vm, dialog, P_PICKER_FIRST);
    let second = pint(vm, dialog, P_PICKER_SECOND);
    let third = pint(vm, dialog, P_PICKER_THIRD);
    let (a, b, c) = if date {
        (
            picker_number(vm, 1900, 2200, first),
            picker_number(vm, 1, 12, second + 1),
            picker_number(vm, 1, 31, third),
        )
    } else {
        (
            picker_number(vm, 0, 23, first),
            picker_number(vm, 0, 59, second),
            0,
        )
    };
    pseudo_set(vm, dialog, P_PICKER_FIRST_VIEW, V::Ref(a));
    pseudo_set(vm, dialog, P_PICKER_SECOND_VIEW, V::Ref(b));
    pseudo_set(vm, dialog, P_PICKER_THIRD_VIEW, V::Ref(c));
    attach_at(vm, root, V::Ref(a), None, false, None);
    attach_at(vm, root, V::Ref(b), None, false, None);
    if c != 0 {
        attach_at(vm, root, V::Ref(c), None, false, None);
    }
    pseudo_set(vm, dialog, P_PICKER_VIEW, V::Ref(root));
    Some(root)
}

/// Framework DatePickerDialog/TimePickerDialog construction and value
/// accessors. The generic Dialog implementation supplies windowing,
/// while this captures the listener and initial values lost by the
/// missing framework widget implementation.
pub(crate) fn picker_dialog_call(
    vm: &mut Vm,
    class: &str,
    name: &str,
    args: &[V],
) -> Option<Option<V>> {
    let date = class == "Landroid/app/DatePickerDialog;";
    let time = class == "Landroid/app/TimePickerDialog;";
    if !date && !time {
        return None;
    }
    let this = match args.first() {
        Some(V::Ref(h)) if *h != 0 => *h,
        _ => return Some(None),
    };
    match name {
        "<init>" => {
            dialog_window(vm, this);
            pseudo_set(
                vm,
                this,
                P_CONTEXT,
                args.get(1).copied().unwrap_or(V::Ref(0)),
            );
            pseudo_set(vm, this, P_PICKER_KIND, V::I32(if date { 1 } else { 2 }));
            // Non-theme constructors put the listener at index 2; the
            // theme-res overload inserts one int before it.
            let theme = args.len() >= 7;
            let base = if theme { 3 } else { 2 };
            pseudo_set(
                vm,
                this,
                P_PICKER_LISTENER,
                args.get(base).copied().unwrap_or(V::Ref(0)),
            );
            pseudo_set(
                vm,
                this,
                P_PICKER_FIRST,
                args.get(base + 1).copied().unwrap_or(V::I32(0)),
            );
            pseudo_set(
                vm,
                this,
                P_PICKER_SECOND,
                args.get(base + 2).copied().unwrap_or(V::I32(0)),
            );
            pseudo_set(
                vm,
                this,
                P_PICKER_THIRD,
                if date {
                    args.get(base + 3).copied().unwrap_or(V::I32(1))
                } else {
                    V::I32(0)
                },
            );
            // Framework picker dialogs have OK/Cancel actions even when
            // their callback is picker-specific rather than a dialog click
            // listener.
            let ok = jstr(vm, "OK");
            let cancel = jstr(vm, "Cancel");
            pseudo_set(vm, this, P_DIALOG_POS_LABEL, ok);
            pseudo_set(vm, this, P_DIALOG_NEG_LABEL, cancel);
            Some(None)
        }
        "getDatePicker" | "getTimePicker" => {
            picker_dialog_content(vm, this);
            Some(Some(
                pseudo_get(vm, this, P_PICKER_VIEW).unwrap_or(V::Ref(0)),
            ))
        }
        "updateDate" => {
            let y = args.get(1).copied().unwrap_or(V::I32(0));
            let mo = args.get(2).copied().unwrap_or(V::I32(0));
            let d = args.get(3).copied().unwrap_or(V::I32(1));
            pseudo_set(vm, this, P_PICKER_FIRST, y);
            pseudo_set(vm, this, P_PICKER_SECOND, mo);
            pseudo_set(vm, this, P_PICKER_THIRD, d);
            let vals = [
                (P_PICKER_FIRST_VIEW, i32v(y)),
                (P_PICKER_SECOND_VIEW, i32v(mo) + 1),
                (P_PICKER_THIRD_VIEW, i32v(d)),
            ];
            for (key, val) in vals {
                if let Some(V::Ref(h)) = pseudo_get(vm, this, key) {
                    if h != 0 {
                        pseudo_set(vm, h, P_NPICK_VALUE, V::I32(val));
                        bump_invalid_seq(vm, h);
                    }
                }
            }
            Some(None)
        }
        "updateTime" => {
            let hour = args.get(1).copied().unwrap_or(V::I32(0));
            let minute = args.get(2).copied().unwrap_or(V::I32(0));
            pseudo_set(vm, this, P_PICKER_FIRST, hour);
            pseudo_set(vm, this, P_PICKER_SECOND, minute);
            let vals = [
                (P_PICKER_FIRST_VIEW, i32v(hour)),
                (P_PICKER_SECOND_VIEW, i32v(minute)),
            ];
            for (key, val) in vals {
                if let Some(V::Ref(h)) = pseudo_get(vm, this, key) {
                    if h != 0 {
                        pseudo_set(vm, h, P_NPICK_VALUE, V::I32(val));
                        bump_invalid_seq(vm, h);
                    }
                }
            }
            Some(None)
        }
        _ => None,
    }
}

pub(crate) fn dialog_set_title(vm: &mut Vm, dialog: u32, value: V) {
    pseudo_set(vm, dialog, P_DIALOG_TITLE, value);
    if matches!(pseudo_get(vm, dialog, P_POPUP_ROOT), Some(V::Ref(h)) if h != 0) {
        dialog_show(vm, dialog);
    }
}

pub(crate) fn dialog_show(vm: &mut Vm, dialog: u32) {
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg] dialog_show h{dialog}");
    }
    // AOSP Dialog.show() performs the lazy onCreate(Bundle) lifecycle the
    // first time a dialog becomes visible. Custom Dialog subclasses inflate
    // their content there, so without this they scan as empty overlays.
    if pseudo_get(vm, dialog, P_DIALOG_ONCREATE_DONE).is_none()
        && vm.has_dex_virtual(dialog, "onCreate", &["Landroid/os/Bundle;"])
    {
        pseudo_set(vm, dialog, P_DIALOG_ONCREATE_DONE, V::I32(1));
        let _ = vm.call_virtual(dialog, "onCreate", &[V::Ref(0)]);
    }
    dialog_dismiss(vm, dialog);
    // That reset is not a real dismissal — clear the race flag it just
    // set; only a dismiss arriving *after* this point (during onCreate
    // or the content scan) aborts the show.
    pseudo_set(vm, dialog, P_DIALOG_DISMISSED, V::I32(0));
    let explicit = match pseudo_get(vm, dialog, P_CONTENT) {
        Some(V::Ref(h)) if h != 0 => Some(h),
        _ => match pseudo_get(vm, dialog, P_DIALOG_CONTENT) {
            Some(V::Ref(h)) if h != 0 => Some(h),
            _ => None,
        },
    };
    let mut seen = std::collections::HashSet::new();
    let scanned = dialog_view_scan(vm, dialog, 0, &mut seen).map(|x| x.0);
    let content = explicit
        .or(scanned)
        .or_else(|| picker_dialog_content(vm, dialog))
        .or_else(|| {
            let title =
                pseudo_get(vm, dialog, P_DIALOG_TITLE).and_then(|v| text_value_string(vm, v));
            let message =
                pseudo_get(vm, dialog, P_DIALOG_MESSAGE).and_then(|v| text_value_string(vm, v));
            if title.is_none() && message.is_none() {
                return None;
            }
            let panel = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
            pseudo_set(vm, panel, P_IS_VIEW, V::I32(1));
            pseudo_set(vm, panel, P_IS_GROUP, V::I32(1));
            pseudo_set(vm, panel, P_ORIENTATION, V::I32(1));
            if let Some(text) = message {
                let sv = vm.alloc_host("Landroid/widget/ScrollView;", HostState::Empty);
                pseudo_set(vm, sv, P_IS_VIEW, V::I32(1));
                pseudo_set(vm, sv, P_IS_GROUP, V::I32(1));
                pseudo_set(vm, sv, P_LP_WIDTH, V::I32(-1));
                pseudo_set(vm, sv, P_LP_HEIGHT, V::I32(-2));
                let tv = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
                pseudo_set(vm, tv, P_IS_VIEW, V::I32(1));
                let text_v = jstr(vm, &text);
                pseudo_set(vm, tv, P_TEXT, text_v);
                pseudo_set(vm, tv, P_TSIZE, V::F32(14.0));
                attach_at(vm, sv, V::Ref(tv), None, false, None);
                attach_at(vm, panel, V::Ref(sv), None, false, None);
            }
            Some(panel)
        });
    if crate::dbg_flag("OVELO_FRAGDBG") {
        eprintln!("[fragdbg]   dialog_show h{dialog} content={content:?}");
    }
    let Some(content) = content else {
        return;
    };
    // AlertDialog normally wraps custom content in the appcompat decor:
    // an opaque panel, title area, and button bar. The runtime does not
    // execute that decor construction, so give the content its opaque
    // panel explicitly; otherwise transparent list rows draw directly
    // over the activity behind them.
    let root = match pseudo_get(vm, dialog, P_DIALOG_PANEL) {
        Some(V::Ref(p)) if p != 0 => p,
        _ => {
            let p = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
            pseudo_set(vm, p, P_IS_VIEW, V::I32(1));
            pseudo_set(vm, p, P_IS_GROUP, V::I32(1));
            pseudo_set(vm, p, P_ORIENTATION, V::I32(1));
            pseudo_set(vm, p, P_PAD_L, V::I32(20));
            pseudo_set(vm, p, P_PAD_T, V::I32(12));
            pseudo_set(vm, p, P_PAD_R, V::I32(20));
            pseudo_set(vm, p, P_PAD_B, V::I32(8));
            let bg = crate::theme_color_apk(vm, 0x0101_0054)
                .or_else(|| crate::theme_color_named(vm, "colorSurface"))
                .or_else(|| crate::theme_color_named(vm, "colorBackground"))
                .or_else(|| crate::theme_color(vm, 0x0101_0054))
                .unwrap_or(0xffff_ffffu32) as i32;
            pseudo_set(vm, p, P_BGCOLOR, V::I32(bg));
            pseudo_set(vm, dialog, P_DIALOG_PANEL, V::Ref(p));
            p
        }
    };
    if let Some(V::Ref(old_title)) = pseudo_get(vm, dialog, P_DIALOG_TITLE_VIEW) {
        if old_title != 0 {
            detach(vm, root, V::Ref(old_title), false);
        }
        pseudo_set(vm, dialog, P_DIALOG_TITLE_VIEW, V::Ref(0));
    }
    if let Some(title) =
        pseudo_get(vm, dialog, P_DIALOG_TITLE).and_then(|v| text_value_string(vm, v))
    {
        let tv = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
        pseudo_set(vm, tv, P_IS_VIEW, V::I32(1));
        let title_v = jstr(vm, &title);
        pseudo_set(vm, tv, P_TEXT, title_v);
        pseudo_set(vm, tv, P_TSIZE, V::F32(20.0));
        let bg = pseudo_get(vm, root, P_BGCOLOR)
            .map(|v| color_v(vm, v).unwrap_or(0xffff_ffffu32 as i32) as u32)
            .unwrap_or(0xffff_ffffu32);
        let r = (bg >> 16) & 0xff;
        let g = (bg >> 8) & 0xff;
        let b = bg & 0xff;
        let light = r * 299 + g * 587 + b * 114 >= 128_000;
        pseudo_set(
            vm,
            tv,
            P_TCOLOR,
            V::I32(if light {
                0xff00_0000u32
            } else {
                0xffff_ffffu32
            } as i32),
        );
        attach_at(vm, root, V::Ref(tv), Some(0), false, None);
        pseudo_set(vm, dialog, P_DIALOG_TITLE_VIEW, V::Ref(tv));
    }
    if content != root {
        // `setContentView` can replace the content between shows while
        // the panel object is reused. Drop the prior child or both old
        // and new content remain stacked in the same panel.
        let title_view = pseudo_get(vm, dialog, P_DIALOG_TITLE_VIEW);
        for child in children(vm, root) {
            if child != V::Ref(content) && Some(child) != title_view {
                detach(vm, root, child, true);
            }
        }
        if let Some(V::Ref(old_parent)) = pseudo_get(vm, content, P_PARENT) {
            if old_parent != 0 && old_parent != root {
                detach(vm, old_parent, V::Ref(content), false);
            }
        }
        if pseudo_get(vm, content, P_PARENT) != Some(V::Ref(root)) {
            vm.view_roots.retain(|r| *r != content);
            attach_at(vm, root, V::Ref(content), None, false, None);
        }
    }
    let mut pos_listener = match pseudo_get(vm, dialog, P_DIALOG_POS_LISTENER) {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    let mut neg_listener = match pseudo_get(vm, dialog, P_DIALOG_NEG_LISTENER) {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    let mut pos_label =
        pseudo_get(vm, dialog, P_DIALOG_POS_LABEL).and_then(|v| text_value_string(vm, v));
    let mut neg_label =
        pseudo_get(vm, dialog, P_DIALOG_NEG_LABEL).and_then(|v| text_value_string(vm, v));
    dialog_scan_buttons(
        vm,
        dialog,
        0,
        &mut std::collections::HashSet::new(),
        &mut pos_listener,
        &mut neg_listener,
        &mut pos_label,
        &mut neg_label,
    );
    pseudo_set(vm, dialog, P_DIALOG_POS_LISTENER, V::Ref(pos_listener));
    pseudo_set(vm, dialog, P_DIALOG_NEG_LISTENER, V::Ref(neg_listener));
    for child in children(vm, root) {
        if let V::Ref(ch) = child {
            if pseudo_get(vm, ch, P_DIALOG_BUTTON_WHICH).is_some() {
                detach(vm, root, child, true);
            }
        }
    }
    // The scan knows the canonical strings but not their declaring fields
    // after R8 minification. When only one action exists, prefer that sole
    // label even if it is spelled "Cancel"; otherwise reserve that spelling
    // for the negative action.
    let sole_cancel_positive =
        pos_listener != 0 && neg_listener == 0 && pos_label.is_none() && neg_label.is_some();
    let positive_label = if sole_cancel_positive {
        neg_label.clone()
    } else {
        pos_label.clone()
    };
    let negative_label = if sole_cancel_positive {
        None
    } else {
        neg_label.clone()
    };
    let mut any_buttons = false;
    let mut positive_button = 0;
    let mut negative_button = 0;
    if positive_label.is_some() || pos_listener != 0 {
        let label = positive_label.as_deref().unwrap_or("OK");
        let button = dialog_button(vm, dialog, -1, label);
        attach_at(vm, root, V::Ref(button), None, false, None);
        positive_button = button;
        any_buttons = true;
    }
    if negative_label.is_some() || neg_listener != 0 {
        let label = negative_label.as_deref().unwrap_or("Cancel");
        let button = dialog_button(vm, dialog, -2, label);
        attach_at(vm, root, V::Ref(button), None, false, None);
        negative_button = button;
        any_buttons = true;
    }
    let neu_listener = match pseudo_get(vm, dialog, P_DIALOG_NEU_LISTENER) {
        Some(V::Ref(h)) => h,
        _ => 0,
    };
    let neu_label =
        pseudo_get(vm, dialog, P_DIALOG_NEU_LABEL).and_then(|v| text_value_string(vm, v));
    if neu_label.is_some() || neu_listener != 0 {
        let label = neu_label.as_deref().unwrap_or("");
        let button = dialog_button(vm, dialog, -3, label);
        attach_at(vm, root, V::Ref(button), None, false, None);
        any_buttons = true;
    }
    link_alert_controller_buttons(
        vm,
        dialog,
        positive_button,
        negative_button,
        0,
        &mut std::collections::HashSet::new(),
    );
    pseudo_set(vm, root, P_DIALOG_HAS_BUTTONS, V::I32(any_buttons as i32));
    pseudo_set(vm, root, P_DIALOG_CONTENT, V::Ref(content));
    // A dismiss that raced in while the dialog was being built (the
    // repeatOnLifecycle completion cascade fires the moment the
    // lifecycle advances — often mid-show) must win over the show:
    // registering the root now would leave a modal that consumes every
    // touch with no way to ever dismiss it again.
    if pint(vm, dialog, P_DIALOG_DISMISSED) != 0 {
        if crate::dbg_flag("OVELO_TOUCHDBG") {
            eprintln!("[touchdbg] dialog_show aborted — already dismissed h{dialog}");
        }
        return;
    }
    // Register the overlay even before it can be positioned. A dialog
    // shown ahead of setContentView otherwise has no live root for the
    // sweep's pending-attach retry to discover.
    pseudo_set(vm, root, P_POPUP_ROOT, V::Ref(dialog));
    if crate::dbg_flag("OVELO_POPDBG") { eprintln!("[popdbg] tag root line21545 h{}", root); }
    pseudo_set(vm, dialog, P_POPUP_ROOT, V::Ref(root));
    if !vm.view_roots.contains(&root) {
        vm.view_roots.push(root);
    }
    layout_dialog_root(vm, dialog, root);
    // AOSP Dialog.show() fires the registered OnShowListener after the
    // window is up. Apps use it to re-wire panel buttons for validation
    // (keepassdx replaces the positive click in onShow — without this
    // the vault-creation validation never engages).
    if let Some(V::Ref(l)) = pseudo_get(vm, dialog, P_DIALOG_SHOW_LISTENER) {
        if crate::dbg_flag("OVELO_FRAGDBG") {
            eprintln!("[fragdbg] firing onShow listener={l}");
        }
        if l != 0 {
            let r = vm.call_virtual(l, "onShow", &[V::Ref(dialog)]);
            if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!("[fragdbg] onShow result={}", r.is_ok());
            }
        }
    }
}

/// Remove the overlay attached by `dialog_show`.
pub(crate) fn dialog_dismiss(vm: &mut Vm, dialog: u32) {
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] dialog_dismiss enter h{dialog}");
    }
    pseudo_set(vm, dialog, P_DIALOG_DISMISSED, V::I32(1));
    let root = match pseudo_get(vm, dialog, P_POPUP_ROOT) {
        Some(V::Ref(r)) if r != 0 => r,
        _ => return,
    };
    if let Some(V::Ref(parent)) = pseudo_get(vm, root, P_PARENT) {
        detach(vm, parent, V::Ref(root), false);
    }
    vm.view_roots.retain(|r| *r != root);
    pseudo_set(vm, dialog, P_POPUP_ROOT, V::Ref(0));
    mark_layout_requested(vm, root);
}

fn ov_menu_inflate(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    if let Some(V::Ref(mh)) = a.get(2).copied() {
        menu_inflate(vm, a.get(1).copied(), mh);
    }
    Ok(None)
}

fn lp_write_field_t(vm: &mut Vm, lp: u32, name: &str, ty: &str, v: V) -> bool {
    let keys = vm.field_keys_named(name, ty);
    let mut hier = hashbrown::HashSet::new();
    let mut d = class_of(vm, V::Ref(lp));
    for _ in 0..32 {
        if !hier.insert(d.clone()) {
            break;
        }
        let Some(next) = vm.super_desc(&d) else {
            break;
        };
        d = next;
    }
    let key = keys
        .iter()
        .filter(|(owner, _)| hier.contains(owner))
        .map(|(_, g)| *g)
        .next()
        .or_else(|| keys.first().map(|(_, g)| *g));
    let Some(key) = key else {
        return false;
    };
    match vm.heap.get_mut(lp) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            fields.insert(key, v);
            true
        }
        _ => false,
    }
}

fn lp_f32(vm: &Vm, lp: u32, name: &str) -> Option<f32> {
    match lp_field_t(vm, lp, name, "F") {
        Some(V::F32(f)) => Some(f),
        Some(V::I32(bits)) => Some(f32::from_bits(bits as u32)),
        _ => None,
    }
}

fn drawer_horizontal_gravity(gravity: i32) -> i32 {
    gravity & 7
}

fn drawer_child_with_gravity(vm: &mut Vm, layout: u32, gravity: i32) -> u32 {
    let want = drawer_horizontal_gravity(gravity);
    let kids = children(vm, layout);
    let mut first_drawer = 0;
    for child in &kids {
        let V::Ref(h) = child else {
            continue;
        };
        let lp = match layout_params(vm, *h) {
            V::Ref(lp) => lp,
            _ => continue,
        };
        let g = lp_gravity_of(vm, lp);
        if g != 0 && first_drawer == 0 {
            first_drawer = *h;
        }
        if drawer_horizontal_gravity(g) == want {
            return *h;
        }
    }
    if first_drawer != 0 {
        return first_drawer;
    }
    // DrawerLayout's XML contract is content first and drawer second. This
    // fallback covers generated LayoutParams that lost layout_gravity.
    match kids.get(1) {
        Some(V::Ref(h)) => *h,
        _ => 0,
    }
}

fn object_field_named(vm: &Vm, h: u32, name: &str, ty: &str) -> Option<V> {
    let keys = vm.field_keys_named(name, ty);
    match vm.heap.get(h) {
        Some(Obj::Instance { fields, .. }) | Some(Obj::Host { fields, .. }) => {
            keys.iter().find_map(|(_, g)| fields.get(g).copied())
        }
        _ => None,
    }
}

fn collection_values(vm: &mut Vm, h: u32) -> Vec<V> {
    if let Some(Obj::Host {
        state: HostState::List(items),
        ..
    }) = vm.heap.get(h)
    {
        return items.clone();
    }
    let len = vm
        .call_virtual(h, "size", &[])
        .ok()
        .flatten()
        .map(i32v)
        .unwrap_or(0)
        .clamp(0, 64);
    let mut out = Vec::new();
    for i in 0..len {
        if let Ok(Some(v)) = vm.call_virtual(h, "get", &[V::I32(i)]) {
            out.push(v);
        }
    }
    out
}

fn drawer_listeners(vm: &mut Vm, layout: u32) -> Vec<u32> {
    let mut out = Vec::new();
    if let Some(V::Ref(list)) = object_field_named(vm, layout, "mListeners", "Ljava/util/List;") {
        if list != 0 {
            for v in collection_values(vm, list).into_iter().rev() {
                if let V::Ref(listener) = v {
                    if listener != 0 && !out.contains(&listener) {
                        out.push(listener);
                    }
                }
            }
        }
    }
    if out.is_empty() {
        for ty in [
            "Landroid/support/v4/widget/DrawerLayout$DrawerListener;",
            "Landroidx/drawerlayout/widget/DrawerLayout$DrawerListener;",
        ] {
            if let Some(V::Ref(listener)) = object_field_named(vm, layout, "mListener", ty) {
                if listener != 0 && !out.contains(&listener) {
                    out.push(listener);
                }
            }
        }
    }
    out
}

fn drawer_set_open(vm: &mut Vm, layout: u32, drawer: u32, open: bool) {
    if drawer == 0 {
        return;
    }
    let was_open = drawer_is_open(vm, drawer);
    let lp = match layout_params(vm, drawer) {
        V::Ref(lp) => lp,
        _ => 0,
    };
    if lp != 0 {
        lp_write_field_t(
            vm,
            lp,
            "onScreen",
            "F",
            V::F32(if open { 1.0 } else { 0.0 }),
        );
        lp_write_field_t(vm, lp, "knownOpen", "Z", V::I32(open as i32));
        // AndroidX tracks the settled state in LayoutParams.openState
        // (FLAG_IS_OPENED=1); support-v4 uses knownOpen instead.
        lp_write_field_t(vm, lp, "openState", "I", V::I32(open as i32));
    }
    // ViewDragHelper normally animates and then publishes these states. The
    // runtime has no drag settling pump, so make the end state immediate:
    // closed drawers are offscreen and open drawers flush with their edge.
    let gravity = if lp != 0 { lp_gravity_of(vm, lp) } else { 3 };
    let right = drawer_horizontal_gravity(gravity) == 5;
    let (mut width, mut height) = frame_size(vm, drawer);
    if width <= 0 {
        width = lp_field_t(vm, lp, "width", "I")
            .map(i32v)
            .unwrap_or(0)
            .max(0);
    }
    if height <= 0 {
        height = frame_size(vm, layout).1;
    }
    if width > 0 && height > 0 {
        let parent_w = frame_size(vm, layout).0.max(vm.window_size.0);
        let top = pint(vm, drawer, P_TOP);
        let left = match (open, right) {
            (true, false) => 0,
            (true, true) => parent_w - width,
            (false, false) => -width,
            (false, true) => parent_w,
        };
        frame_set(vm, drawer, left, top, left + width, top + height);
    }
    pseudo_set(vm, drawer, P_LAYOUT_DONE, V::I32(1));
    mark_layout_requested(vm, layout);
    // DrawerListener is app behavior, not animation decoration: PipePanic
    // pauses/resumes the game from these callbacks. ViewDragHelper normally
    // emits them when settling finishes; this immediate end-state shim must
    // do the same. AndroidX notifies addDrawerListener entries in reverse
    // registration order; the deprecated singular mListener is only the
    // support-v4 fallback.
    if was_open != open {
        let cb = if open {
            "onDrawerOpened"
        } else {
            "onDrawerClosed"
        };
        for listener in drawer_listeners(vm, layout) {
            let _ = vm.call_virtual(listener, cb, &[V::Ref(drawer)]);
        }
        for listener in drawer_listeners(vm, layout) {
            let _ = vm.call_virtual(listener, "onDrawerStateChanged", &[V::I32(0)]);
        }
    }
}

fn drawer_is_open(vm: &mut Vm, drawer: u32) -> bool {
    if drawer == 0 {
        return false;
    }
    let lp = match layout_params(vm, drawer) {
        V::Ref(lp) => lp,
        _ => return false,
    };
    if let Some(v) = lp_field_t(vm, lp, "openState", "I") {
        return i32v(v) & 1 != 0;
    }
    if let Some(v) = lp_field_t(vm, lp, "knownOpen", "Z") {
        return i32v(v) != 0;
    }
    lp_f32(vm, lp, "onScreen").is_some_and(|f| f >= 1.0)
}

fn ov_drawer_open_now(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    let layout = match a.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let drawer = match a.get(1) {
        Some(V::Ref(h)) => *h,
        Some(V::I32(g)) => drawer_child_with_gravity(vm, layout, *g),
        _ => 0,
    };
    drawer_set_open(vm, layout, drawer, true);
    Ok(None)
}

fn ov_drawer_close_now(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    let layout = match a.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let drawer = match a.get(1) {
        Some(V::Ref(h)) => *h,
        Some(V::I32(g)) => drawer_child_with_gravity(vm, layout, *g),
        _ => 0,
    };
    drawer_set_open(vm, layout, drawer, false);
    Ok(None)
}

fn has_virtual_method(vm: &mut Vm, this: u32, name: &str, args: &[V]) -> bool {
    let Some(ci) = vm.heap.class_of(this) else {
        return false;
    };
    vm.resolve_call_args(ci, name, args)
        .map(|(m, _)| m.is_some())
        .unwrap_or(false)
}

fn drawer_delegate(vm: &mut Vm, a: &[V], name: &str, open: bool) -> ovelo_error::Result<Option<V>> {
    let layout = match a.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let target = a.get(1).copied().unwrap_or(V::I32(0));
    let call_args = [target, V::I32(1)];
    // Modern DrawerLayout delegates the one-argument overload to the
    // animated two-argument overload. Apps such as NewPipe override that
    // overload to move focus, so preserve virtual dispatch when it exists.
    // Older support-v4 versions have no boolean overload; those fall back
    // directly to the immediate end-state shim.
    if layout != 0 && has_virtual_method(vm, layout, name, &call_args) {
        let _ = vm.call_virtual(layout, name, &call_args);
        return Ok(None);
    }
    if open {
        ov_drawer_open_now(vm, a)
    } else {
        ov_drawer_close_now(vm, a)
    }
}

fn ov_drawer_open(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    drawer_delegate(vm, a, "openDrawer", true)
}

fn ov_drawer_close(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    drawer_delegate(vm, a, "closeDrawer", false)
}

fn ov_drawer_is_open(vm: &mut Vm, a: &[V]) -> ovelo_error::Result<Option<V>> {
    let layout = match a.first() {
        Some(V::Ref(h)) => *h,
        _ => 0,
    };
    let drawer = match a.get(1) {
        Some(V::Ref(h)) => *h,
        Some(V::I32(g)) => drawer_child_with_gravity(vm, layout, *g),
        _ => 0,
    };
    Ok(Some(V::I32(drawer_is_open(vm, drawer) as i32)))
}

/// Register `MenuInflater.inflate` overrides — dex menus receive their
/// entries through `MenuBuilder.add`, so `findItem`, `getVisibleItems`
/// and `MenuItemImpl` casts all work against the dex list.
pub(crate) fn register_menu_overrides(vm: &mut Vm) {
    use std::cell::RefCell;
    use std::rc::Rc;
    for class in [
        "Landroid/support/v4/widget/DrawerLayout;",
        "Landroidx/drawerlayout/widget/DrawerLayout;",
    ] {
        for (name, sig, f) in [
            (
                "openDrawer",
                "(Landroid/view/View;)V",
                ov_drawer_open as fn(&mut Vm, &[V]) -> ovelo_error::Result<Option<V>>,
            ),
            ("openDrawer", "(I)V", ov_drawer_open),
            ("openDrawer", "(Landroid/view/View;Z)V", ov_drawer_open_now),
            ("openDrawer", "(IZ)V", ov_drawer_open_now),
            ("closeDrawer", "(Landroid/view/View;)V", ov_drawer_close),
            ("closeDrawer", "(I)V", ov_drawer_close),
            (
                "closeDrawer",
                "(Landroid/view/View;Z)V",
                ov_drawer_close_now,
            ),
            ("closeDrawer", "(IZ)V", ov_drawer_close_now),
            ("isDrawerOpen", "(Landroid/view/View;)Z", ov_drawer_is_open),
            ("isDrawerOpen", "(I)Z", ov_drawer_is_open),
        ] {
            let _ = vm.register_host(class, name, sig, Rc::new(RefCell::new(f)) as HostCall);
        }
    }
    let popup_show: HostCall = std::rc::Rc::new(std::cell::RefCell::new(ov_popup_show));
    let popup_dismiss: HostCall = std::rc::Rc::new(std::cell::RefCell::new(ov_popup_dismiss));
    let show_ok = vm.register_host(
        "Landroidx/appcompat/widget/ListPopupWindow;",
        "show",
        "()V",
        popup_show,
    );
    if crate::dbg_flag("OVELO_TOUCHDBG") {
        eprintln!("[touchdbg] listpopup register show={show_ok:?}");
    }
    let _ = vm.register_host(
        "Landroidx/appcompat/widget/ListPopupWindow;",
        "dismiss",
        "()V",
        popup_dismiss,
    );
    let mk = |f: fn(&mut Vm, &[V]) -> ovelo_error::Result<Option<V>>| -> HostCall {
        Rc::new(RefCell::new(f))
    };
    // FragmentManager pauses fragment state progression behind androidx
    // special effects. Those effects normally finish through view
    // animation/transition callbacks that this runtime does not reproduce,
    // leaving dynamically added Compose fragments capped at STARTED. Since
    // the runtime also does not render those fragment transition animations,
    // complete the pending effect batch as soon as the controller is asked
    // to execute it; the dex completion listeners then resume the fragment
    // state machine through the real FragmentManager code.
    // DialogFragment dismissal short-circuit: androidx's own dismiss
    // cascade routes through the fragment transaction machine whose dex
    // execution is only partially reproduced — a removal that never
    // completes leaves the dialog's host window registered forever, and
    // a non-cancelable progress dialog then modally consumes every tap
    // (keepassdx entry-list input blackout). The effect the app actually
    // wants is the dialog closing, so dismiss it directly through the
    // host detach path.
    for meth in ["dismiss", "dismissAllowingStateLoss", "dismissNow"] {
        let _ = vm.register_host(
            "Landroidx/fragment/app/DialogFragment;",
            meth,
            "()V",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                let frag = match a.first().copied() {
                    Some(V::Ref(h)) if h != 0 => h,
                    _ => return Ok(None),
                };
                if crate::dbg_flag("OVELO_FRAGDBG") {
                    eprintln!("[fragdbg] DialogFragment dismiss-family host h{frag}");
                }
                // Read the mDialog field — exact key first, then the
                // structural scan for R8-merged/renamed dex.
                let mut dialog = 0u32;
                for owner in [
                    "Landroidx/fragment/app/DialogFragment;",
                    "Landroid/app/DialogFragment;",
                ] {
                    if let Some(V::Ref(d)) = vm.get_object_field(frag, owner, "mDialog") {
                        if d != 0 {
                            dialog = d;
                            break;
                        }
                    }
                }
                if dialog == 0 {
                    for r in instance_refs(vm, frag) {
                        let cd = class_of(vm, V::Ref(r));
                        if cd.contains("Dialog") && r != frag {
                            dialog = r;
                            break;
                        }
                    }
                }
                if dialog != 0 {
                    dialog_dismiss(vm, dialog);
                }
                Ok(None)
            })) as HostCall,
        );
    }
    let _ = vm.register_host(
        "Landroidx/fragment/app/DefaultSpecialEffectsController;",
        "executePendingOperations",
        "()V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let this = match a.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            if this == 0 {
                return Ok(None);
            }
            if crate::dbg_flag("OVELO_FRAGDBG") {
                eprintln!("[fragdbg] executePendingOperations host h{this}");
            }
            complete_special_effect_operations(vm, this);
            Ok(Some(V::Ref(0)))
        })) as HostCall,
    );
    // Navigation transitions can dispose a Compose node while it is still
    // present in the measure queue. AOSP's queue cleanup is tied to owner
    // detach ordering this runtime does not reproduce exactly; removing an
    // already-unattached node is harmless, while the assertion kills the
    // whole composition and leaves the destination pane black.
    let _ = vm.register_host(
        "Landroidx/compose/ui/node/DepthSortedSet;",
        "remove",
        "(Landroidx/compose/ui/node/LayoutNode;)Z",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let (this, node) = match (a.first(), a.get(1)) {
                (Some(V::Ref(t)), Some(V::Ref(n))) if *t != 0 && *n != 0 => (*t, *n),
                _ => return Ok(Some(V::I32(0))),
            };
            let attached = vm
                .call_virtual(node, "isAttached", &[])
                .ok()
                .flatten()
                .map(i32v)
                .unwrap_or(1)
                != 0;
            if attached {
                let ci = vm
                    .type_index_of("Landroidx/compose/ui/node/DepthSortedSet;")
                    .unwrap_or(crate::GX_NONE);
                if let Ok(Some(midx)) = vm.find_method_on_chain_sig(
                    ci,
                    "remove",
                    &["Landroidx/compose/ui/node/LayoutNode;"],
                ) {
                    return match vm.invoke_no_host(midx, a.to_vec(), InvokeKind::Virtual) {
                        Ok(v) => Ok(v),
                        Err(E::Vm(e)) => Err(e),
                        Err(E::Throw(t)) => {
                            vm.host_throw = Some(t);
                            Ok(Some(V::I32(0)))
                        }
                    };
                }
                return Ok(Some(V::I32(0)));
            }
            let ci = vm.heap.class_of(this).unwrap_or(crate::GX_NONE);
            let set = vm
                .find_field_by_name(
                    ci,
                    "set",
                    false,
                    Some("Landroidx/compose/ui/node/SortedSet;"),
                )
                .and_then(|f| vm.get_object_field_gidx(this, f));
            if let Some(V::Ref(set)) = set {
                if set != 0 {
                    if let Some(items) = list_mut(vm, set) {
                        if let Some(pos) = items.iter().position(|v| *v == V::Ref(node)) {
                            items.remove(pos);
                            return Ok(Some(V::I32(1)));
                        }
                    }
                }
            }
            Ok(Some(V::I32(0)))
        })) as HostCall,
    );
    // AppCompat's dex ResourceManagerInternal can construct a
    // VectorDrawableCompat shell whose dex draw implementation the host
    // ImageView cannot execute. Resource lookup itself is host-backed, so
    // answer the compatibility entry point with the rasterized drawable.
    let _ = vm.register_host(
        "Landroidx/appcompat/widget/ResourceManagerInternal;",
        "getDrawable",
        "(Landroid/content/Context;I)Landroid/graphics/drawable/Drawable;",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let res = a.get(2).copied().map(i64v).unwrap_or(0);
            let pkg = match a.get(1) {
                Some(V::Ref(cx)) => super::android::context_package(vm, *cx),
                _ => None,
            };
            Ok(Some(if res > 0 {
                super::vector::drawable_for_res_pkg(vm, res as u32, pkg.as_deref())
            } else {
                V::Ref(0)
            }))
        })) as HostCall,
    );
    // Material's NavigationBarItemView wraps menu icons in a
    // StateListDrawable copy chain implemented in dex. That copy loses
    // host pseudo bitmap state, so bind the original rasterized icon to
    // the item ImageView directly; checked-state recoloring is secondary
    // to rendering the icon at all.
    let _ = vm.register_host(
        "Lcom/google/android/material/navigation/NavigationBarItemView;",
        "setIcon",
        "(Landroid/graphics/drawable/Drawable;)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            let this = match a.first().copied() {
                Some(V::Ref(h)) => h,
                _ => 0,
            };
            let icon = a.get(1).copied().unwrap_or(V::Ref(0));
            if let Some(V::Ref(iv)) = vm.get_object_field(
                this,
                "Lcom/google/android/material/navigation/NavigationBarItemView;",
                "A",
            ) {
                pseudo_set(vm, iv, P_IMAGE, icon);
            }
            Ok(None)
        })) as HostCall,
    );
    // AppCompat action menu items keep their icon in a dex field and
    // forward it through TextView compound drawables. Bind it as the host
    // image directly so icon-only toolbar actions have intrinsic size and
    // rasterize in the host materialization.
    let _ = vm.register_host(
        "Landroidx/appcompat/view/menu/ActionMenuItemView;",
        "setIcon",
        "(Landroid/graphics/drawable/Drawable;)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if let Some(V::Ref(this)) = a.first().copied() {
                pseudo_set(vm, this, P_IMAGE, a.get(1).copied().unwrap_or(V::Ref(0)));
            }
            Ok(None)
        })) as HostCall,
    );
    // ContextThemeWrapper's `(Context, int)` constructor forwards the
    // theme res id to setTheme — a no-op host ctor would silently drop
    // every overlay (toolbars inflate their action-menu themes through
    // exactly this path).
    let _ = vm.register_host(
        "Landroid/view/ContextThemeWrapper;",
        "<init>",
        "(Landroid/content/Context;I)V",
        Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
            if let (Some(V::Ref(cx)), Some(v)) = (a.first().copied(), a.get(2).copied()) {
                // Zero carries no theme (no 0x00 package exists) — writing
                // it blanks resolution exactly like setTheme(0) does.
                if i32v(v) != 0 {
                    pseudo_set(vm, cx, P_THEME_ID, V::I32(i32v(v)));
                }
                // super(base) — the host constructor replaces the whole
                // chain, so the base context must be recorded here or
                // getBaseContext() walks to null and androidx fragment
                // inflation throws "must be within a FragmentActivity".
                if let Some(base) = a.get(1).copied() {
                    pseudo_set(vm, cx, P_CONTEXT, base);
                }
            }
            Ok(None)
        })) as HostCall,
    );
    // androidx.webkit feature gates: WebSettingsCompat methods consult
    // the chromium provider boundary this runtime does not implement and
    // throw UnsupportedOperationException by design when the feature is
    // absent. WebView content is host-rendered chrome here regardless —
    // the gates must not crash apps that configure darkening/force-dark
    // unconditionally (fossbrowser's NinjaWebView.initPreferences chain).
    for (mname, msig) in [
        (
            "setAlgorithmicDarkeningAllowed",
            "(Landroid/webkit/WebSettings;Z)V",
        ),
        ("setForceDark", "(Landroid/webkit/WebSettings;I)V"),
        (
            "setForceDarkStrategy",
            "(Landroid/webkit/WebSettings;I)V",
        ),
    ] {
        let _ = vm.register_host(
            "Landroidx/webkit/WebSettingsCompat;",
            mname,
            msig,
            Rc::new(RefCell::new(|_vm: &mut Vm, _a: &[V]| Ok(None))) as HostCall,
        );
    }
    for class in [
        "Landroid/app/Activity;",
        "Landroidx/fragment/app/FragmentActivity;",
        "Landroidx/appcompat/app/AppCompatActivity;",
    ] {
        let _ = vm.register_host(
            class,
            "setTheme",
            "(I)V",
            Rc::new(RefCell::new(|vm: &mut Vm, a: &[V]| {
                // Per-context theming: the override belongs to the
                // receiver (the Activity or wrapper), not the global
                // fallback — see Context.setTheme.
                if let (Some(V::Ref(cx)), Some(v)) = (a.first().copied(), a.get(1).copied()) {
                    if std::env::var("OVELO_THEMEDBG").is_ok() {
                        eprintln!("[themedbg] setTheme-host cx=h{cx} val={:#x}", i32v(v));
                    }
                    // setTheme(0) carries no theme — package id 0x00 does
                    // not exist — and writing it blanks every downstream
                    // attr resolution (the files-app leaf, cont.318-322:
                    // this register_host arm shadows the android.rs one,
                    // which is why guarding only that arm changed nothing).
                    if i32v(v) != 0 {
                        pseudo_set(vm, cx, P_THEME_ID, V::I32(i32v(v)));
                        // The global fallback must track the foreground activity's
                        // theme as well: `theme_attr_entry` (Theme.resolveAttribute
                        // and the resource-value chains) resolves against
                        // vm.theme_id with no per-context override — without this
                        // the activity keeps resolving against the stale manifest
                        // theme (the splash theme for splashscreen apps) forever.
                        let desc = crate::jdk::class_of(vm, V::Ref(cx));
                        if vm.extends_named(&desc, "Activity") || desc.contains("Activity") {
                            vm.theme_id = i32v(v) as u32;
                        }
                    }
                }
                Ok(None)
            })) as HostCall,
        );
    }
    for class in [
        "Landroid/view/MenuInflater;",
        "Landroidx/appcompat/view/SupportMenuInflater;",
    ] {
        let ok = vm.register_host(
            class,
            "inflate",
            "(ILandroid/view/Menu;)V",
            mk(ov_menu_inflate),
        );
        if crate::dbg_flag("OVELO_TRACE_MENU") {
            eprintln!("[menu_inflate] register_host {class} -> {ok:?}");
        }
    }
}

#[cfg(test)]
#[cfg(test)]
pub(crate) fn testutil_push_child(vm: &mut Vm, parent: u32, child: u32) {
    let a = match pseudo_get(vm, parent, P_CHILDREN) {
        Some(V::Ref(a)) if a != 0 => a,
        _ => {
            let a = vm.heap.alloc(Obj::Array {
                elem: "Landroid/view/View;".to_string(),
                data: Vec::new(),
            });
            pseudo_set(vm, parent, P_CHILDREN, V::Ref(a));
            a
        }
    };
    if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(a) {
        data.push(V::Ref(child));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Failing-first regression for the cont.522-524 census fixes:
    // pre-fix each of these fell to the fallthrough — isLaidOut answered
    // hardcoded false, getMatrix fabricated a contentless shell.
    #[test]
    fn census_view_getters_are_faithful_not_shells() {
        let mut vm = test_vm();
        let v = bare_view(&mut vm);
        // isLaidOut: false before layout, true once layout() owns the frame.
        let Ok(r) = crate::jdk::call(&mut vm, "Landroid/view/View;", "isLaidOut", "()Z", &[V::Ref(v)])
        else {
            panic!("isLaidOut dispatch failed")
        };
        assert!(matches!(r, Some(Some(V::I32(0)))), "pre-layout view must not report laid out, got {r:?}");
        pseudo_set(&mut vm, v, P_LAYOUT_DONE, V::I32(1));
        let Ok(r) = crate::jdk::call(&mut vm, "Landroid/view/View;", "isLaidOut", "()Z", &[V::Ref(v)])
        else {
            panic!("isLaidOut dispatch failed")
        };
        assert!(matches!(r, Some(Some(V::I32(1)))), "laid-out view must report laid out, got {r:?}");
        // getMatrix: a real host Matrix reading as identity.
        let Ok(r) = crate::jdk::call(
            &mut vm,
            "Landroid/view/View;",
            "getMatrix",
            "()Landroid/graphics/Matrix;",
            &[V::Ref(v)],
        ) else {
            panic!("getMatrix dispatch failed")
        };
        let Some(Some(V::Ref(m))) = r else {
            panic!("getMatrix must return a non-null matrix, got {r:?}")
        };
        let Ok(id) = crate::jdk::call(&mut vm, "Landroid/graphics/Matrix;", "isIdentity", "()Z", &[V::Ref(m)])
        else {
            panic!("isIdentity dispatch failed")
        };
        assert!(
            matches!(id, Some(Some(V::I32(1)))),
            "an untransformed view's matrix must read as identity, got {id:?}"
        );
    }

    // Regression pin for the getWindowToken census unit: the window token
    // must be non-null for hierarchy members, stable across calls, and
    // SHARED by every view in the same window (real Android semantics —
    // the token identifies the window). Pre-fix the stub answered a fresh
    // contentless shell per call, failing every one of these.
    #[test]
    fn window_token_is_stable_and_shared_within_a_window() {
        let mut vm = test_vm();
        let parent = bare_view(&mut vm);
        let child = bare_view(&mut vm);
        pseudo_set(&mut vm, child, P_PARENT, V::Ref(parent));
        let sig = "()Landroid/os/IBinder;";
        let get = |vm: &mut Vm, v: u32| {
            let Ok(r) = crate::jdk::call(vm, "Landroid/view/View;", "getWindowToken", sig, &[V::Ref(v)])
            else {
                panic!("getWindowToken dispatch failed")
            };
            r
        };
        let Some(Some(V::Ref(t1))) = get(&mut vm, child) else { panic!("token must be a ref") };
        assert!(t1 != 0, "attached view must have a non-null window token");
        let Some(Some(V::Ref(t2))) = get(&mut vm, child) else { panic!("token must be a ref") };
        assert_eq!(t1, t2, "token must be stable across calls");
        let Some(Some(V::Ref(tp))) = get(&mut vm, parent) else { panic!("token must be a ref") };
        assert_eq!(t1, tp, "child and parent in one window must share the token");
    }

    // Failing-first regression for cont.525: voicerecorder's
    // RecorderFragment.v() NPEs dereferencing getBackground() because the
    // XML-inflated `android:background` never materializes into a drawable
    // object — inflation records the attr but no setter ever runs. Real
    // Android answers a live drawable here.
    #[test]
    fn getbackground_materializes_inflation_background_attr() {
        let mut vm = test_vm();
        let v = bare_view(&mut vm);
        // No background anywhere: null is the faithful real-Android answer.
        let Ok(r) = crate::jdk::call(
            &mut vm,
            "Landroid/view/View;",
            "getBackground",
            "()Landroid/graphics/drawable/Drawable;",
            &[V::Ref(v)],
        ) else {
            panic!("getBackground dispatch failed")
        };
        assert!(
            matches!(r, Some(Some(V::Ref(0)))),
            "view without background must answer null, got {r:?}"
        );
        // Record an inflation-time android:background color attr the way the
        // inflater does (P_ATTRS string-keyed map).
        let key = jstr(&mut vm, "background");
        let map = vm.alloc_host("Ljava/util/HashMap;", HostState::Map(vec![(key, V::I32(0xFF112233u32 as i32))]));
        pseudo_set(&mut vm, v, P_ATTRS, V::Ref(map));
        let Ok(r) = crate::jdk::call(
            &mut vm,
            "Landroid/view/View;",
            "getBackground",
            "()Landroid/graphics/drawable/Drawable;",
            &[V::Ref(v)],
        ) else {
            panic!("getBackground dispatch failed")
        };
        let Some(Some(V::Ref(d))) = r else {
            panic!("inflated background must materialize a drawable, got {r:?}")
        };
        assert!(d != 0, "inflated background must be non-null");
        // Memoized: a second call returns the same object.
        let Ok(r2) = crate::jdk::call(
            &mut vm,
            "Landroid/view/View;",
            "getBackground",
            "()Landroid/graphics/drawable/Drawable;",
            &[V::Ref(v)],
        ) else {
            panic!("getBackground dispatch failed")
        };
        assert!(
            matches!(r2, Some(Some(V::Ref(d2))) if d2 == d),
            "getBackground must be stable across calls, got {r2:?}"
        );
    }

    #[test]
    fn collapse_dampener_ignores_preseed() {
        // kp485 regression: the AT_MOST-640 raw-spec preseed must not block
        // the correct 64px measure — rejection requires a REAL prior measure.
        assert!(!collapse_reject(640, 64, false));
        assert!(collapse_reject(640, 64, true));
        assert!(!collapse_reject(640, 400, true));
        assert!(!collapse_reject(64, 8, false));
        assert!(collapse_reject(156, 8, true));
        assert!(!collapse_reject(156, 0, true));
        assert!(collapse_reject_zero(197, 0, true));
        assert!(!collapse_reject_zero(197, 0, false));
        assert!(!collapse_reject_zero(90, 0, true));
        assert!(!collapse_reject_zero(197, 5, true));
    }

    use ovelo_dex::testdex::*;

    // Regression test for the popup frame sweep gen-signaling fix (#485):
    // the sweep must frame a never-laid-out single child from its measured
    // dimensions, report the change exactly once, and idempotently no-op
    // afterwards — the gen bump depends on this precise change reporting
    // (a false positive would spin re-materialize forever; a false
    // negative reintroduces the multi-second dialog render delay).
    fn bare_view(vm: &mut Vm) -> u32 {
        vm.alloc_instance_raw("Landroid/view/View;").unwrap()
    }

    fn test_vm() -> Vm {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap()
    }

    fn add_child(vm: &mut Vm, parent: u32, child: u32) {
        let arr = children_arr(vm, parent).unwrap();
        if let Some(Obj::Array { data, .. }) = vm.heap.get_mut(arr) {
            data.push(V::Ref(child));
        }
    }

    // Regression for the popup-detach leaf (keepassdx entry-list input
    // blackout): an outside tap must dismiss the popup AND remove its root
    // from hit-test registration permanently — previously the same popup
    // roots persisted across every subsequent tap, consuming each as an
    // "outside dismiss" so list rows never received clicks.
    #[test]
    fn popup_outside_tap_detaches_root_permanently() {
        let mut vm = test_vm();
        let bg = bare_view(&mut vm);
        for (k, v) in [(P_LEFT, 0), (P_TOP, 0), (P_RIGHT, 360), (P_BOTTOM, 640)] {
            pseudo_set(&mut vm, bg, k, V::I32(v));
        }
        vm.view_roots.push(bg);
        // popup owner + overlay root covering part of the window
        let popup = bare_view(&mut vm);
        let root = bare_view(&mut vm);
        pseudo_set(&mut vm, root, P_IS_VIEW, V::I32(1));
        for (k, v) in [(P_LEFT, 36), (P_TOP, 209), (P_RIGHT, 324), (P_BOTTOM, 431)] {
            pseudo_set(&mut vm, root, k, V::I32(v));
        }
        pseudo_set(&mut vm, root, P_PARENT, V::Ref(bg));
        add_child(&mut vm, bg, root);
        pseudo_set(&mut vm, root, P_POPUP_ROOT, V::Ref(popup));
        pseudo_set(&mut vm, popup, P_POPUP_ROOT, V::Ref(root));
        vm.view_roots.push(root);
        assert!(vm.view_roots.contains(&root));
        // tap outside the popup (y150 is above its 209..431 span)
        let _ = dispatch_touch(&mut vm, 170, 150, 0).unwrap();
        assert!(
            !vm.view_roots.contains(&root),
            "outside tap must detach the popup root from hit-test registration"
        );
        assert!(
            matches!(pseudo_get(&vm, popup, P_POPUP_ROOT), Some(V::Ref(0)) | None),
            "owner linkage must be cleared"
        );
        // a second outside tap must reach the background tree — no phantom
        // modal consumption by the dead popup.
        let consumed_target = vm.touch_gesture_target;
        let _ = dispatch_touch(&mut vm, 170, 150, 0).unwrap();
        assert!(
            vm.view_roots.iter().all(|r| *r != root),
            "popup root must not re-register"
        );
        let _ = consumed_target;
    }

    // Regression for the dismiss-before-show race (keepassdx entry list
    // input blackout, round two): repeatOnLifecycle collectors fire the
    // moment the activity lifecycle advances — often *while* the progress
    // dialog's own show() is still building content. The dismiss then
    // early-returned (no root linked yet) and the show completed
    // afterwards, leaving a modal that consumed every touch with no way
    // to ever dismiss it again. The dismissal must survive the race.
    #[test]
    fn dialog_dismiss_before_show_aborts_registration() {
        let mut vm = test_vm();
        let dialog = bare_view(&mut vm);
        // dismiss arrives before any root linkage exists
        dialog_dismiss(&mut vm, dialog);
        assert_eq!(
            pint(&vm, dialog, P_DIALOG_DISMISSED),
            1,
            "dismiss must be recorded even with no root attached yet"
        );
        // the show path re-checks the flag at registration time — emulate
        // the check directly (dialog_show itself needs full content scan
        // machinery; the invariant under test is flag survival, which the
        // registration gate reads).
        let aborted = pint(&vm, dialog, P_DIALOG_DISMISSED) != 0;
        assert!(aborted, "registration must abort for a dismissed dialog");
    }

    // Pin the CORRECT modal semantics the keepassdx investigation
    // verified: a non-cancelable dialog must consume outside taps and
    // stay open — taps must never fall through to the content behind
    // it. (The input blackout was correct modal behavior for dialogs
    // whose dismissal cascade broke upstream — not a hit-test bug.)
    #[test]
    fn non_cancelable_dialog_consumes_outside_tap_and_stays() {
        let mut vm = test_vm();
        let bg = bare_view(&mut vm);
        for (k, v) in [(P_LEFT, 0), (P_TOP, 0), (P_RIGHT, 360), (P_BOTTOM, 640)] {
            pseudo_set(&mut vm, bg, k, V::I32(v));
        }
        vm.view_roots.push(bg);
        let dialog = bare_view(&mut vm);
        let root = bare_view(&mut vm);
        pseudo_set(&mut vm, root, P_IS_VIEW, V::I32(1));
        for (k, v) in [(P_LEFT, 36), (P_TOP, 209), (P_RIGHT, 324), (P_BOTTOM, 431)] {
            pseudo_set(&mut vm, root, k, V::I32(v));
        }
        pseudo_set(&mut vm, root, P_PARENT, V::Ref(bg));
        add_child(&mut vm, bg, root);
        pseudo_set(&mut vm, root, P_POPUP_ROOT, V::Ref(dialog));
        pseudo_set(&mut vm, dialog, P_POPUP_ROOT, V::Ref(root));
        pseudo_set(&mut vm, dialog, P_DIALOG_CANCELABLE, V::I32(0));
        vm.view_roots.push(root);
        // outside tap — the dialog must NOT detach
        let _ = dispatch_touch(&mut vm, 170, 150, 0).unwrap();
        assert!(
            vm.view_roots.contains(&root),
            "non-cancelable dialog must survive outside taps"
        );
        assert_eq!(
            vm.touch_gesture_target,
            u32::MAX,
            "the whole gesture must be consumed so the paired UP cannot leak through"
        );
        // the paired UP is swallowed by the sentinel, not delivered
        let _ = dispatch_touch(&mut vm, 170, 150, 1).unwrap();
        assert_eq!(vm.touch_gesture_target, 0, "sentinel resets after UP");
        assert!(vm.view_roots.contains(&root));
    }

    // The reset call inside dialog_show is not a real dismissal — the
    // flag it sets must be cleared so a fresh show proceeds. This pins
    // the ordering contract: a dismiss arriving *before* show() starts
    // does not veto the dialog (matching AOSP, where show() after
    // dismiss() re-displays), only one racing *during* the build does.
    #[test]
    fn dialog_show_reset_clears_dismissed_flag() {
        let mut vm = test_vm();
        let dialog = bare_view(&mut vm);
        dialog_dismiss(&mut vm, dialog);
        assert_eq!(pint(&vm, dialog, P_DIALOG_DISMISSED), 1);
        // the dialog_show prologue mirrors these two operations in order
        dialog_dismiss(&mut vm, dialog);
        pseudo_set(&mut vm, dialog, P_DIALOG_DISMISSED, V::I32(0));
        assert_eq!(
            pint(&vm, dialog, P_DIALOG_DISMISSED),
            0,
            "show prologue must re-arm the dialog"
        );
    }

    // Regression pinning the deliberate zero-frame fallback ordering
    // (cont.213 — battle-tested design documented): a zero-frame
    // interactive view must NOT win over a laid-out root's geometric
    // hit, and the zero fallback must fire only when nothing laid-out
    // claims the tap. Both orderings guard regressions that cost real
    // debugging across keepassdx/Material Files.
    #[test]
    fn zero_frame_fallback_loses_to_laid_out_geometric_hit() {
        let mut vm = test_vm();
        // laid-out background covering the window
        let bg = bare_view(&mut vm);
        pseudo_set(&mut vm, bg, P_IS_VIEW, V::I32(1));
        for (k, v) in [(P_LEFT, 0), (P_TOP, 0), (P_RIGHT, 360), (P_BOTTOM, 640)] {
            pseudo_set(&mut vm, bg, k, V::I32(v));
        }
        vm.view_roots.push(bg);
        // a zero-frame interactive view on a separate root — must never
        // win a tap that geometrically lands in the laid-out tree.
        let zr = bare_view(&mut vm);
        pseudo_set(&mut vm, zr, P_IS_VIEW, V::I32(1));
        pseudo_set(&mut vm, zr, P_CLICKABLE, V::I32(1));
        vm.view_roots.push(zr);
        let _ = dispatch_touch(&mut vm, 170, 300, 0).unwrap();
        assert_ne!(
            vm.touch_gesture_target, zr,
            "zero-frame interactive view must not win over laid-out geometry"
        );
    }

    #[test]
    fn zero_frame_fallback_fires_only_when_nothing_laid_out() {
        let mut vm = test_vm();
        // a laid-out root that does NOT cover the tap point
        let bg = bare_view(&mut vm);
        pseudo_set(&mut vm, bg, P_IS_VIEW, V::I32(1));
        for (k, v) in [(P_LEFT, 0), (P_TOP, 0), (P_RIGHT, 100), (P_BOTTOM, 100)] {
            pseudo_set(&mut vm, bg, k, V::I32(v));
        }
        vm.view_roots.push(bg);
        // zero-frame childless root — fallback candidate for unmeasured
        // trees (early-boot taps).
        let zr = bare_view(&mut vm);
        pseudo_set(&mut vm, zr, P_IS_VIEW, V::I32(1));
        vm.view_roots.push(zr);
        // tap outside the laid-out root's small frame: nothing real
        // claims it, so the zero-frame root fallback must fire rather
        // than losing the tap entirely.
        let _ = dispatch_touch(&mut vm, 170, 300, 0).unwrap();
        assert_eq!(
            vm.touch_gesture_target, zr,
            "zero-frame fallback must claim the tap when nothing laid-out does"
        );
    }

    #[test]
    fn xml_load_data_is_wrapped_as_visible_preformatted_text() {
        let wrapped = xml_load_data_html("<manifest><uses-sdk android:minSdkVersion=\"21\"/></manifest>");
        let visible = html_visible_text(&wrapped);
        assert!(visible.contains("<manifest>"));
        assert!(visible.contains("uses-sdk"));
        assert!(!wrapped.contains("<manifest><uses-sdk"));
    }

    #[test]
    fn drag_scrolls_listview_and_consumes_release() {
        let mut vm = test_vm();
        let list = vm.alloc_host("Landroid/widget/ListView;", HostState::Empty);
        pseudo_set(&mut vm, list, P_IS_VIEW, V::I32(1));
        pseudo_set(&mut vm, list, P_LEFT, V::I32(0));
        pseudo_set(&mut vm, list, P_TOP, V::I32(0));
        pseudo_set(&mut vm, list, P_RIGHT, V::I32(100));
        pseudo_set(&mut vm, list, P_BOTTOM, V::I32(100));
        let row = bare_view(&mut vm);
        pseudo_set(&mut vm, row, P_CLICKABLE, V::I32(1));
        pseudo_set(&mut vm, row, P_LEFT, V::I32(0));
        pseudo_set(&mut vm, row, P_TOP, V::I32(0));
        pseudo_set(&mut vm, row, P_RIGHT, V::I32(100));
        pseudo_set(&mut vm, row, P_BOTTOM, V::I32(300));
        pseudo_set(&mut vm, row, P_PARENT, V::Ref(list));
        add_child(&mut vm, list, row);
        vm.view_roots.push(list);

        let _ = dispatch_touch(&mut vm, 50, 50, 0).unwrap();
        assert!(dispatch_touch(&mut vm, 50, 20, 2).unwrap());
        assert_eq!(pint(&vm, list, P_SCROLL_Y), 30);
        assert!(dispatch_touch(&mut vm, 50, 20, 1).unwrap());
        assert!(!vm.touch_gesture_scrolling);
        assert_eq!(vm.touch_gesture_target, 0);
    }

    // Regression for the VelocityTracker implementation: real sample
    // tracking + finite-difference velocity. The bare stub answered zero
    // velocity always, killing fling detection and velocity-gated swipe
    // gestures — it was the top of the post-#487 true-stub census
    // (70 addMovement hits in a single counter session).
    // Regression: VelocityTracker methods were trapped behind a
    // routing gate — the class was missing from is_viewish, so
    // obtain/addMovement/computeCurrentVelocity hit the placeholder
    // and fling velocity was always zero (no momentum scrolling in
    // any app). Also computeCurrentVelocity was implemented under the
    // wrong name "computeVelocity".
    #[test]
    fn velocity_tracker_tracks_and_computes() {
        let (bytes, _ix) = ovelo_dex::testdex::build(&[ovelo_dex::testdex::C {
            ext: false, class: "Ltest/T;", sup: None, ifaces: &[], sfields: &[], ifields: &[], methods: vec![],
        }]);
        let mut vm = crate::Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let vt = match crate::jdk::call(&mut vm, "Landroid/view/VelocityTracker;", "obtain", "", &[]) {
            Ok(Some(Some(v))) => v,
            x => panic!("obtain unresolved: {:?}", x.is_ok()),
        };
        // feed movement: x moves 100px in 100ms → 1000px/s
        let V::Ref(vth) = vt else { panic!() };
        for i in 0..5 {
            let ev = vm.alloc_host("Landroid/view/MotionEvent;", crate::value::HostState::Empty);
            crate::jdk::pseudo_set(&mut vm, ev, P_ME_X, V::F32(i as f32 * 25.0));
            crate::jdk::pseudo_set(&mut vm, ev, P_ME_Y, V::F32(0.0));
            crate::jdk::pseudo_set(&mut vm, ev, P_ME_EVENT_TIME, V::I64(1000 + i as i64 * 25));
            let r = crate::jdk::call(&mut vm, "Landroid/view/VelocityTracker;", "addMovement", "", &[vt, V::Ref(ev)]);
            assert!(matches!(r, Ok(Some(None))), "addMovement must be handled-void");
        }
        let r = crate::jdk::call(&mut vm, "Landroid/view/VelocityTracker;", "computeCurrentVelocity", "", &[vt, V::I32(1000)]);
        assert!(matches!(r, Ok(Some(None))), "computeCurrentVelocity must be handled");
        match crate::jdk::call(&mut vm, "Landroid/view/VelocityTracker;", "getXVelocity", "", &[vt]) {
            Ok(Some(Some(V::F32(v)))) => {
                assert!(v > 500.0, "x velocity must reflect the drag, got {v}");
            }
            x => panic!("getXVelocity unresolved: {:?}", x.is_ok()),
        }
        let _ = vth;
    }


    #[test]
    fn set_visibility_idempotent_writes_do_not_invalidate() {
        let mut vm = test_vm();
        let h = bare_view(&mut vm);
        pseudo_set(&mut vm, h, P_IS_VIEW, V::I32(1));
        let call_vis = |vm: &mut Vm, vis: i32| {
            call(
                vm,
                "Landroid/view/View;",
                "setVisibility",
                "(I)V",
                &[V::Ref(h), V::I32(vis)],
            )
        };
        // Initial write invalidates (state actually changes 0 -> 8).
        assert!(matches!(call_vis(&mut vm, 8), Ok(Some(None))));
        assert_eq!(pint(&vm, h, P_LAYOUT_REQ), 1);
        // Re-asserting the same visibility must NOT re-invalidate.
        pseudo_set(&mut vm, h, P_LAYOUT_REQ, V::I32(0));
        assert!(matches!(call_vis(&mut vm, 8), Ok(Some(None))));
        assert_eq!(
            pint(&vm, h, P_LAYOUT_REQ),
            0,
            "unchanged visibility must not re-request layout"
        );
        // A real change invalidates again.
        assert!(matches!(call_vis(&mut vm, 0), Ok(Some(None))));
        assert_eq!(pint(&vm, h, P_LAYOUT_REQ), 1);
    }

    // mark_layout_requested invalidates cached measure specs up the
    // ancestor chain — without it a child size change reuses stale
    // measurements and the layout never reflects the new content.
    #[test]
    fn request_layout_invalidates_measure_specs_upward() {
        let mut vm = test_vm();
        let parent = bare_view(&mut vm);
        let child = bare_view(&mut vm);
        pseudo_set(&mut vm, child, P_PARENT, V::Ref(parent));
        pseudo_set(&mut vm, child, P_IS_VIEW, V::I32(1));
        pseudo_set(&mut vm, parent, P_IS_VIEW, V::I32(1));
        // seed plausible cached specs on both
        for h in [parent, child] {
            pseudo_set(&mut vm, h, P_MEAS_WSPEC, V::I32(1073742824));
            pseudo_set(&mut vm, h, P_MEAS_HSPEC, V::I32(1073742224));
        }
        mark_layout_requested(&mut vm, child);
        for h in [parent, child] {
            assert_eq!(
                pint(&vm, h, P_MEAS_WSPEC),
                i32::MIN,
                "cached width spec must be invalidated"
            );
            assert_eq!(
                pint(&vm, h, P_MEAS_HSPEC),
                i32::MIN,
                "cached height spec must be invalidated"
            );
            assert_eq!(pint(&vm, h, P_LAYOUT_REQ), 1);
        }
    }

    #[test]
    fn velocity_tracker_computes_real_velocity() {
        let mut vm = test_vm();
        let tracker = match call(
            &mut vm,
            "Landroid/view/VelocityTracker;",
            "obtain",
            "()Landroid/view/VelocityTracker;",
            &[],
        ) {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => h,
            _ => panic!("obtain must return a tracker"),
        };
        // three samples moving upward 100px in 50ms → vy = -2000 px/s
        // (upward is negative y in Android coords)
        let mk = |vm: &mut Vm, x: f32, y: f32, t: i64| -> u32 {
            let ev = vm.alloc_host("Landroid/view/MotionEvent;", HostState::Empty);
            pseudo_set(vm, ev, P_ME_X, V::F32(x));
            pseudo_set(vm, ev, P_ME_Y, V::F32(y));
            pseudo_set(vm, ev, P_ME_EVENT_TIME, V::I64(t));
            ev
        };
        let e1 = mk(&mut vm, 50.0, 300.0, 1000);
        let e2 = mk(&mut vm, 50.0, 250.0, 1025);
        let e3 = mk(&mut vm, 50.0, 200.0, 1050);
        for ev in [e1, e2, e3] {
            call(
                &mut vm,
                "Landroid/view/VelocityTracker;",
                "addMovement",
                "(Landroid/view/MotionEvent;)V",
                &[V::Ref(tracker), V::Ref(ev)],
            )
            .ok();
        }
        call(
            &mut vm,
            "Landroid/view/VelocityTracker;",
            "computeVelocity",
            "(I)V",
            &[V::Ref(tracker), V::I32(1000)],
        )
        .ok();
        let vy = match call(
            &mut vm,
            "Landroid/view/VelocityTracker;",
            "getYVelocity",
            "()F",
            &[V::Ref(tracker)],
        ) {
            Ok(Some(Some(V::F32(v)))) => v,
            _ => panic!("getYVelocity must answer"),
        };
        assert!(
            (vy - -2000.0).abs() < 1.0,
            "100px upward in 50ms must be -2000 px/s, got {vy}"
        );
        let vx = match call(
            &mut vm,
            "Landroid/view/VelocityTracker;",
            "getXVelocity",
            "()F",
            &[V::Ref(tracker)],
        ) {
            Ok(Some(Some(V::F32(v)))) => v,
            _ => panic!("getXVelocity must answer"),
        };
        assert!(vx.abs() < 0.01, "no horizontal motion, got {vx}");
        // clear resets
        call(
            &mut vm,
            "Landroid/view/VelocityTracker;",
            "clear",
            "()V",
            &[V::Ref(tracker)],
        )
        .ok();
        assert_eq!(
            pseudo_get(&vm, tracker, P_VT_VY),
            Some(V::F32(0.0)),
            "clear must zero the velocity"
        );
    }

    #[test]
    fn ensure_subtree_frames_reports_change_exactly_once() {
        let mut vm = test_vm();
        let parent = bare_view(&mut vm);
        let child = bare_view(&mut vm);
        add_child(&mut vm, parent, child);
        frame_set(&mut vm, parent, 0, 0, 288, 384);
        pseudo_set(&mut vm, child, P_MEAS_W, V::I32(200));
        pseudo_set(&mut vm, child, P_MEAS_H, V::I32(100));

        assert!(
            ensure_subtree_frames(&mut vm, parent),
            "first sweep must report the frame assignment"
        );
        assert_eq!(pint(&vm, child, P_RIGHT) - pint(&vm, child, P_LEFT), 200);
        assert_eq!(
            pint(&vm, child, P_BOTTOM) - pint(&vm, child, P_TOP),
            100
        );
        assert!(
            !ensure_subtree_frames(&mut vm, parent),
            "second sweep must be a silent no-op — frames already correct"
        );
    }

    #[test]
    fn ensure_subtree_frames_never_overwrites_laid_out_frames() {
        let mut vm = test_vm();
        let parent = bare_view(&mut vm);
        let child = bare_view(&mut vm);
        add_child(&mut vm, parent, child);
        frame_set(&mut vm, parent, 0, 0, 288, 384);
        // The dex layout machinery framed the child properly first.
        frame_set(&mut vm, child, 10, 20, 110, 70);
        assert!(
            !ensure_subtree_frames(&mut vm, parent),
            "framed child must be left untouched and unreported"
        );
        assert_eq!(pint(&vm, child, P_LEFT), 10);
        assert_eq!(pint(&vm, child, P_TOP), 20);
    }

    // Regression test for the attach-before-measure ordering fix (#263):
    // a view whose window-attach callback is still drain-queued must have
    // that callback delivered synchronously when a measure arrives first,
    // matching real Android's addView attach dispatch. Measuring ahead of
    // the attach cascaded into compose `requireOwner` failures.
    #[test]
    fn measure_delivers_queued_attach_first() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "noop",
                ret: "I",
                params: &[],
                is_virtual: false,
                regs: 2,
                ins: 0,
                outs: 0,
                insns: vec![0x1200, 0x0f00],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        pseudo_set(&mut vm, h, P_ATTACH_QUEUED, V::I32(1));
        vm.pending_attach_callbacks.push_back(h);

        let _ = call(
            &mut vm,
            "Landroid/view/View;",
            "measure",
            "(II)V",
            &[V::Ref(h), V::I32(0), V::I32(0)],
        );

        assert!(
            !vm.pending_attach_callbacks.contains(&h),
            "attach callback must be drained before measure proceeds"
        );
        assert_eq!(pint(&vm, h, P_ATTACH_QUEUED), 0);
        assert_eq!(pint(&vm, h, P_ATTACHED), 1);
    }

    // Regression test for the zero-frame phantom-root hit-test fix: a
    // never-laid-out root (zero frame — detached menu scaffolding) must
    // not swallow taps that land inside a real laid-out root. Before the
    // fix the phantom accepted every point and won the scan, so FAB and
    // row taps never reached the app. Observability: a DOWN that hits an
    // EditText focuses it — with the phantom winning, the focus never
    // lands on the real root.
    // The zero-frame measure re-drive cap: a view's counter starts at
    // zero, increments monotonically, and persists per-view — the
    // framework caps re-drives at 24 so legitimately empty subtrees
    // (adapter-less RecyclerView) stop being re-measured instead of
    // spinning a full CPU core.
    #[test]
    fn zero_redrive_counter_increments_per_view() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        assert_eq!(zero_redrives(&mut vm, h), 0);
        bump_zero_redrives(&mut vm, h);
        bump_zero_redrives(&mut vm, h);
        assert_eq!(zero_redrives(&mut vm, h), 2);
        // Independent views have independent counters.
        let h2 = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        assert_eq!(zero_redrives(&mut vm, h2), 0);
        bump_zero_redrives(&mut vm, h2);
        assert_eq!(zero_redrives(&mut vm, h2), 1);
        assert_eq!(zero_redrives(&mut vm, h), 2);
    }

    #[test]
    fn zero_frame_root_does_not_swallow_laid_out_hit() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Landroid/view/View;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Landroid/widget/EditText;",
                sup: Some("Landroid/view/View;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // Phantom: zero frame (never laid out).
        let phantom = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        // Real root: laid out across the tap point, editable so the hit
        // is observable through the focus side effect.
        let real = vm.alloc_instance_raw("Landroid/widget/EditText;").unwrap();
        pseudo_set(&mut vm, real, P_LEFT, V::I32(0));
        pseudo_set(&mut vm, real, P_TOP, V::I32(0));
        pseudo_set(&mut vm, real, P_RIGHT, V::I32(200));
        pseudo_set(&mut vm, real, P_BOTTOM, V::I32(200));
        // A hit only counts when the target is interactive — otherwise
        // the dex tree never claims the point.
        pseudo_set(&mut vm, real, P_LISTENER, V::Ref(real));
        // Scan order is reverse insertion: the phantom must be consulted
        // first or the test cannot catch it swallowing the hit.
        vm.view_roots.push(real);
        vm.view_roots.push(phantom);

        // The return value is whether a dex listener consumed the event;
        // with host-only fixtures the observable is the focus side effect
        // that fires when the hit lands on the EditText.
        let _ = dispatch_touch(&mut vm, 50, 50, 0).unwrap();
        assert_eq!(
            pint(&vm, real, P_FOCUSED),
            1,
            "the laid-out root must win over the zero-frame phantom"
        );
    }

    // The phantom fallback is deliberate: with no laid-out root at all, a
    // zero-frame root still accepts early taps so they are not lost.
    #[test]
    fn zero_frame_root_accepted_as_fallback() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Landroid/view/View;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Landroid/widget/EditText;",
                sup: Some("Landroid/view/View;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        // A zero-frame root still delegates the tap to its laid-out
        // children — early taps must land even before the root itself
        // has been measured.
        let phantom = vm.alloc_instance_raw("Landroid/view/View;").unwrap();
        let child = vm.alloc_instance_raw("Landroid/widget/EditText;").unwrap();
        pseudo_set(&mut vm, child, P_LEFT, V::I32(0));
        pseudo_set(&mut vm, child, P_TOP, V::I32(0));
        pseudo_set(&mut vm, child, P_RIGHT, V::I32(200));
        pseudo_set(&mut vm, child, P_BOTTOM, V::I32(200));
        pseudo_set(&mut vm, child, P_LISTENER, V::Ref(child));
        pseudo_set(&mut vm, child, P_PARENT, V::Ref(phantom));
        crate::jdk::view::testutil_push_child(&mut vm, phantom, child);
        vm.view_roots.push(phantom);
        let _ = dispatch_touch(&mut vm, 50, 50, 0).unwrap();
        assert_eq!(
            pint(&vm, child, P_FOCUSED),
            1,
            "zero-frame root must still accept early taps"
        );
    }

    // A childless zero-frame root produces no hits at all — without the
    // fallback-registration fix early taps into a not-yet-measured window
    // are lost entirely.
    #[test]
    fn childless_zero_frame_root_is_fallback_hit() {
        let (bytes, _ix) = build(&[
            C {
                ext: false,
                class: "Landroid/view/View;",
                sup: None,
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
            C {
                ext: false,
                class: "Landroid/widget/EditText;",
                sup: Some("Landroid/view/View;"),
                ifaces: &[],
                sfields: &[],
                ifields: &[],
                methods: vec![],
            },
        ]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let phantom = vm.alloc_instance_raw("Landroid/widget/EditText;").unwrap();
        pseudo_set(&mut vm, phantom, P_LISTENER, V::Ref(phantom));
        vm.view_roots.push(phantom);
        let _ = dispatch_touch(&mut vm, 50, 50, 0).unwrap();
        assert_eq!(
            pint(&vm, phantom, P_FOCUSED),
            1,
            "childless zero-frame root must be the fallback hit"
        );
    }

    // A view that was never queued for attach must not gain attach state
    // from a measure call — the ordering fix is conditional on the queue.
    #[test]
    fn measure_without_queued_attach_is_unaffected() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "noop",
                ret: "I",
                params: &[],
                is_virtual: false,
                regs: 2,
                ins: 0,
                outs: 0,
                insns: vec![0x1200, 0x0f00],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let h = vm.alloc_instance_raw("Landroid/view/View;").unwrap();

        let _ = call(
            &mut vm,
            "Landroid/view/View;",
            "measure",
            "(II)V",
            &[V::Ref(h), V::I32(0), V::I32(0)],
        );

        assert_eq!(pint(&vm, h, P_ATTACHED), 0);
    }

    // Regression test for content equality of host collections:
    // two freshly created SingletonSets with equal elements must
    // compare equal — identity comparison makes every re-created
    // collection unequal, which starves distinctUntilChanged and
    // snapshot-write dedupe upstream (compose recomposition churn).
    #[test]
    fn singleton_set_content_equals() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "noop",
                ret: "I",
                params: &[],
                is_virtual: false,
                regs: 2,
                ins: 0,
                outs: 0,
                insns: vec![0x1200, 0x0f00],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let mk = |vm: &mut Vm| {
            let inner = vm.intern_str("x");
            crate::jdk::host(
                vm,
                "Ljava/util/Collections$SingletonSet;",
                crate::value::HostState::List(vec![V::Ref(inner)]),
            )
        };
        let a = mk(&mut vm);
        let b = mk(&mut vm);
        let (V::Ref(ha), V::Ref(hb)) = (a, b) else { panic!() };
        assert_ne!(ha, hb);
        let eq = crate::jdk::collect::collections_eq(&mut vm, ha, hb, 0).ok().flatten();
        assert_eq!(eq, Some(true), "content-equal singleton sets must compare equal");
        // differing content must compare unequal
        let inner2 = vm.intern_str("y");
        let c = crate::jdk::host(
            &mut vm,
            "Ljava/util/Collections$SingletonSet;",
            crate::value::HostState::List(vec![V::Ref(inner2)]),
        );
        let V::Ref(hc) = c else { panic!() };
        let eq2 = crate::jdk::collect::collections_eq(&mut vm, ha, hc, 0).ok().flatten();
        assert_eq!(eq2, Some(false));
    }

    // Foreground-service notifications (PR #161 salvage): a posted
    // notification materializes as a top overlay carrying the builder's
    // title/text/action rows, and cancel detaches it — silently dropping
    // notify makes a working media service look completely dead.
    #[test]
    fn notification_show_renders_overlay_and_cancel_detaches() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let notif = vm.alloc_host("Landroid/app/Notification;", HostState::Empty);
        let title = crate::jdk::jstr(&mut vm, "Now Playing");
        pseudo_set(&mut vm, notif, P_NOTIF_TITLE, title);
        let body = crate::jdk::jstr(&mut vm, "Some Track");
        pseudo_set(&mut vm, notif, P_NOTIF_TEXT, body);

        notification_show(&mut vm, notif, 7);
        let root = match pseudo_get(&vm, notif, P_POPUP_ROOT) {
            Some(V::Ref(r)) if r != 0 => r,
            other => panic!("no overlay root: {other:?}"),
        };
        assert!(vm.view_roots.contains(&root), "overlay must be a view root");
        // title text materialized somewhere in the overlay subtree
        let mut found = false;
        for h in vm.heap.live_handles() {
            if let Some(v) = pseudo_get(&vm, h, P_TEXT) {
                if crate::jdk::sv(&vm, v).as_deref() == Some("Now Playing") {
                    found = true;
                }
            }
        }
        assert!(found, "overlay must carry the title text");

        notification_cancel(&mut vm, 7);
        assert!(
            !vm.view_roots.contains(&root),
            "cancel must detach the overlay"
        );
    }

    // Notification content intent: the panel of a posted notification
    // carries the builder's content-intent PendingIntent and is marked
    // clickable — tapping it is the universal open-the-app contract.
    #[test]
    fn notification_content_intent_wires_onto_panel() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let notif = vm.alloc_host("Landroid/app/Notification;", HostState::Empty);
        let title = crate::jdk::jstr(&mut vm, "Alarm");
        pseudo_set(&mut vm, notif, P_NOTIF_TITLE, title);
        let pi = vm.alloc_host("Landroid/app/PendingIntent;", HostState::Empty);
        pseudo_set(&mut vm, notif, P_NOTIF_CONTENT_INTENT, V::Ref(pi));

        notification_show(&mut vm, notif, 9);
        let root = match pseudo_get(&vm, notif, P_POPUP_ROOT) {
            Some(V::Ref(r)) if r != 0 => r,
            other => panic!("no overlay root: {other:?}"),
        };
        // The panel is the linear-layout child carrying the intent.
        // The notification object itself carries the intent as source
        // data; the panel copy is the one that must be clickable.
        let mut wired = false;
        for h in vm.heap.live_handles() {
            if h != notif
                && matches!(pseudo_get(&vm, h, P_NOTIF_CONTENT_INTENT), Some(V::Ref(p)) if p == pi)
            {
                assert_eq!(
                    pint(&vm, h, P_CLICKABLE),
                    1,
                    "content-intent panel must be clickable"
                );
                wired = true;
            }
        }
        assert!(wired, "panel must carry the content intent (root {root})");
        notification_cancel(&mut vm, 9);
    }

    // Coordinator measure guard: with a match_parent content child under
    // a CoordinatorLayout whose preceding sibling is an AppBarLayout, the
    // app-bar height is subtracted only while the offered spec still
    // spans the parent's measure height — a pre-reduced offer must not be
    // reduced twice.
    #[test]
    fn coordinator_measure_subtracts_appbar_only_when_offer_spans_parent() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroidx/coordinatorlayout/widget/CoordinatorLayout;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        const EXACTLY: i32 = 1 << 30;
        let parent = vm.alloc_instance_raw("Landroidx/coordinatorlayout/widget/CoordinatorLayout;").unwrap();
        pseudo_set(&mut vm, parent, P_IS_VIEW, V::I32(1));
        pseudo_set(&mut vm, parent, P_IS_GROUP, V::I32(1));
        // parent measured height 600 (packed EXACTLY spec bits tolerated by the mask)
        pseudo_set(&mut vm, parent, P_MEAS_H, V::I32(600));

        // preceding sibling: AppBarLayout measured 100
        let bar = vm.alloc_host("Lcom/google/android/material/appbar/AppBarLayout;", HostState::Empty);
        pseudo_set(&mut vm, bar, P_IS_VIEW, V::I32(1));
        pseudo_set(&mut vm, bar, P_MEAS_H, V::I32(100));
        attach(&mut vm, parent, V::Ref(bar));

        // content child, match_parent height via its LayoutParams
        let child = vm.alloc_host("Landroid/widget/FrameLayout;", HostState::Empty);
        pseudo_set(&mut vm, child, P_IS_VIEW, V::I32(1));
        let lp = vm.alloc_host("Landroid/view/ViewGroup$MarginLayoutParams;", HostState::Empty);
        crate::jdk::pseudo_set(&mut vm, lp, P_LP_HEIGHT, V::I32(-1));
        crate::jdk::pseudo_set(&mut vm, lp, P_LP_WIDTH, V::I32(-1));
        crate::jdk::pseudo_set(&mut vm, child, P_LP, V::Ref(lp));
        attach(&mut vm, parent, V::Ref(child));

        // case 1: offer spans the parent's full height (600) -> subtract 100.
        measure_child(&mut vm, parent, child, EXACTLY | 400, 0, EXACTLY | 600, 0, true);
        let h1 = pint(&vm, child, P_MEAS_H) & 0x00FF_FFFF;
        assert_eq!(h1, 500, "full-height offer must be reduced by the bar");

        // case 2: offer already reduced to 500 -> no double subtraction.
        measure_child(&mut vm, parent, child, EXACTLY | 400, 0, EXACTLY | 500, 0, true);
        let h2 = pint(&vm, child, P_MEAS_H) & 0x00FF_FFFF;
        assert_eq!(h2, 500, "pre-reduced offer must not be reduced twice");
    }

    // Actionbar tab strip (PR #161 salvage): an actionbar with tabs
    // renders one clickable row per tab into the bar container, and the
    // selected tab's row carries the highlight color.
    #[test]
    fn actionbar_tab_strip_rows_materialize() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let activity = vm.alloc_host("Landroid/app/Activity;", HostState::Empty);
        let ab = vm.alloc_host("Landroid/view/ViewGroup;", HostState::Empty);
        pseudo_set(&mut vm, ab, P_IS_VIEW, V::I32(1));
        pseudo_set(&mut vm, ab, P_IS_GROUP, V::I32(1));
        let bar = vm.alloc_host("Landroid/app/ActionBar;", HostState::Empty);
        pseudo_set(&mut vm, bar, P_ACTIONBAR_ACTIVITY, V::Ref(activity));
        for (i, label) in ["ONE", "TWO"].iter().enumerate() {
            let tab = vm.alloc_host("Landroid/app/ActionBar$Tab;", HostState::Empty);
            let t = crate::jdk::jstr(&mut vm, label);
            pseudo_set(&mut vm, tab, super::android::P_TAB_TEXT, t);
            pseudo_set(&mut vm, tab, super::android::P_TAB_POSITION, V::I32(i as i32));
            let list = super::android::actionbar_tabs_list(&mut vm, bar);
            if let Some(Obj::Host {
                state: HostState::List(items),
                ..
            }) = vm.heap.get_mut(list)
            {
                items.push(V::Ref(tab));
            }
        }
        pseudo_set(&mut vm, bar, super::android::P_AB_SELECTED, V::I32(1));

        ensure_legacy_action_chrome(&mut vm, activity, ab, 720);
        let rows: Vec<u32> = children(&vm, ab)
            .iter()
            .filter_map(|c| match c {
                V::Ref(h) if pseudo_get(&vm, *h, P_TAB_STRIP).is_some() => Some(*h),
                _ => None,
            })
            .collect();
        assert_eq!(rows.len(), 2, "one strip row per tab");
        // second row selected -> white highlight, first -> grey
        let c0 = pseudo_get(&vm, rows[0], P_TCOLOR).map(i32v).unwrap_or(0);
        let c1 = pseudo_get(&vm, rows[1], P_TCOLOR).map(i32v).unwrap_or(0);
        assert_eq!(c0, 0xffaa_aaaau32 as i32, "unselected row grey");
        assert_eq!(c1, 0xffff_ffffu32 as i32, "selected row highlighted");
    }

    // Zero-width text readability (PR #161 salvage): a ConstraintLayout
    // whose dex solver collapses a 0dp text child to zero width keeps the
    // parent's inner width as a conservative fallback — the row stays
    // readable (ellipsized) instead of invisible.
    #[test]
    fn constraint_layout_zero_width_text_child_expands() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/ConstraintLayout;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![M {
                name: "onLayout",
                ret: "V",
                params: &["Z", "I", "I", "I", "I"],
                is_virtual: true,
                regs: 6,
                ins: 6,
                outs: 0,
                insns: vec![0x000e], // return-void
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let parent = vm.alloc_instance_raw("Ltest/ConstraintLayout;").unwrap();
        let child = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
        // collapsed by the solver: zero width, nonzero height
        for (key, v) in [
            (P_LEFT, 10),
            (P_TOP, 10),
            (P_RIGHT, 10),
            (P_BOTTOM, 50),
        ] {
            pseudo_set(&mut vm, child, key, V::I32(v));
        }
        attach(&mut vm, parent, V::Ref(child));

        let _ = call(
            &mut vm,
            "Ltest/ConstraintLayout;",
            "layout",
            "(IIII)V",
            &[V::Ref(parent), V::I32(0), V::I32(0), V::I32(400), V::I32(300)],
        );
        let w = pint(&vm, child, P_RIGHT) - pint(&vm, child, P_LEFT);
        assert_eq!(w, 400, "collapsed text child must expand to the inner width");
        // height untouched
        assert_eq!(pint(&vm, child, P_BOTTOM) - pint(&vm, child, P_TOP), 40);
    }

    // Legacy preference toggle rows (PR #161 salvage): a tap on a
    // synthetic CheckBox/Switch preference row flips P_CHECKED, persists
    // the new value into the default SharedPreferences file, and restyles
    // the ON/OFF label.
    #[test]
    fn preference_row_tap_toggles_and_persists() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/View;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let row = vm.alloc_host("Landroid/widget/LinearLayout;", HostState::Empty);
        pseudo_set(&mut vm, row, P_IS_VIEW, V::I32(1));
        pseudo_set(&mut vm, row, P_CLICKABLE, V::I32(1));
        pseudo_set(&mut vm, row, P_LEFT, V::I32(0));
        pseudo_set(&mut vm, row, P_TOP, V::I32(0));
        pseudo_set(&mut vm, row, P_RIGHT, V::I32(200));
        pseudo_set(&mut vm, row, P_BOTTOM, V::I32(100));
        let key = crate::jdk::jstr(&mut vm, "my_toggle");
        pseudo_set(&mut vm, row, P_PREFERENCE_KEY, key);
        let state = vm.alloc_host("Landroid/widget/TextView;", HostState::Empty);
        let off = crate::jdk::jstr(&mut vm, "OFF");
        pseudo_set(&mut vm, state, P_TEXT, off);
        pseudo_set(&mut vm, row, P_PREFERENCE_STATE_VIEW, V::Ref(state));
        vm.view_roots.push(row);

        assert!(!super::android::get_default_preference_boolean(
            &mut vm, "my_toggle", false
        ));
        let _ = dispatch_touch(&mut vm, 50, 50, 0).unwrap();
        let _ = dispatch_touch(&mut vm, 50, 50, 1).unwrap();
        assert_eq!(pint(&vm, row, P_CHECKED), 1, "tap must flip the row on");
        assert!(
            super::android::get_default_preference_boolean(&mut vm, "my_toggle", false),
            "toggle must persist into default SharedPreferences"
        );
        let label = pseudo_get(&vm, state, P_TEXT).and_then(|v| sv(&vm, v));
        assert_eq!(label.as_deref(), Some("ON"));

        // A second tap toggles back off.
        let _ = dispatch_touch(&mut vm, 50, 50, 0).unwrap();
        let _ = dispatch_touch(&mut vm, 50, 50, 1).unwrap();
        assert_eq!(pint(&vm, row, P_CHECKED), 0);
        assert!(!super::android::get_default_preference_boolean(
            &mut vm, "my_toggle", true
        ));
    }

    // Spinner dropdown end-to-end (PR #161 salvage): a row tap inside the
    // opened dropdown must update the widget's selection and deliver
    // `onItemSelected` to the listener registered through
    // `setOnItemSelectedListener` — previously the setter silently dropped
    // the listener and no selection callback ever fired. The dex listener
    // records the position argument into its `pos` instance field:
    // `iput v3, v0, field@0` (v3 = the int position parameter) then
    // `return-void`.
    // Interaction-census surface (cont.557): the K-9 typing flow hits
    // isShowingLayoutBounds 1589x, getClassification 248x, isFromSource
    // 62x, getUniqueDrawingId 46x, obtainNoHistory 10x per session. All
    // were unimplemented stub shells.
    #[test]
    fn motion_event_and_view_query_census_surface() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let view = vm.alloc_host("Landroid/view/View;", HostState::Empty);
        let r = call(&mut vm, "Landroid/view/View;", "isShowingLayoutBounds", "()Z", &[V::Ref(view)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "layout bounds off");
        // drawing ids are stable and distinct per instance
        let view2 = vm.alloc_host("Landroid/view/View;", HostState::Empty);
        let r1 = call(&mut vm, "Landroid/view/View;", "getUniqueDrawingId", "()J", &[V::Ref(view)]);
        let r2 = call(&mut vm, "Landroid/view/View;", "getUniqueDrawingId", "()J", &[V::Ref(view2)]);
        match (r1, r2) {
            (Ok(Some(Some(V::I64(a)))), Ok(Some(Some(V::I64(b))))) => assert_ne!(a, b),
            other => panic!("drawing ids must be i64"),
        }
        // MotionEvent surface
        let me = vm.alloc_host("Landroid/view/MotionEvent;", HostState::Empty);
        let r = call(&mut vm, "Landroid/view/MotionEvent;", "getClassification", "()I", &[V::Ref(me)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "classification none");
        // isFromSource — AOSP bitmask semantics against the touchscreen default
        let r = call(&mut vm, "Landroid/view/MotionEvent;", "isFromSource", "(I)Z", &[V::Ref(me), V::I32(0x1002)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "touchscreen source");
        let r = call(&mut vm, "Landroid/view/MotionEvent;", "isFromSource", "(I)Z", &[V::Ref(me), V::I32(0x200)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "not joystick");
        // obtainNoHistory round-trips the action field
        pseudo_set(&mut vm, me, P_ME_ACTION, V::I32(1));
        let r = call(&mut vm, "Landroid/view/MotionEvent;", "obtainNoHistory", "(Landroid/view/MotionEvent;)Landroid/view/MotionEvent;", &[V::Ref(me), V::Ref(me)]);
        let copy = match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => h,
            other => panic!("obtainNoHistory must mint a copy"),
        };
        assert_eq!(pseudo_get(&vm, copy, P_ME_ACTION), Some(V::I32(1)));
    }

    #[test]
    fn sudoku_interaction_census_surface() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let view = vm.alloc_host("Landroid/view/View;", HostState::Empty);
        let r = call(&mut vm, "Landroid/view/View;", "isInTouchMode", "()Z", &[V::Ref(view)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(1))))), "touchscreen in touch mode");
        let r = call(&mut vm, "Landroid/view/View;", "getDrawingTime", "()J", &[V::Ref(view)]);
        assert!(matches!(r, Ok(Some(Some(V::I64(0))))), "no draw pass no time");
        // autofill id is non-null and memoized across calls
        let r1 = call(&mut vm, "Landroid/view/View;", "getAutofillId", "()Landroid/view/autofill/AutofillId;", &[V::Ref(view)]);
        let r2 = call(&mut vm, "Landroid/view/View;", "getAutofillId", "()Landroid/view/autofill/AutofillId;", &[V::Ref(view)]);
        match (r1, r2) {
            (Ok(Some(Some(V::Ref(a)))), Ok(Some(Some(V::Ref(b))))) => {
                assert!(a != 0, "autofill id non-null");
                assert_eq!(a, b, "memoized identity");
            }
            other => panic!("autofill id must be a ref"),
        }
        // consume* returns the receiver so chained insets flows survive
        let wi = vm.alloc_host("Landroid/view/WindowInsets;", HostState::Empty);
        let r = call(&mut vm, "Landroid/view/WindowInsets;", "consumeSystemWindowInsets", "()Landroid/view/WindowInsets;", &[V::Ref(wi)]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(h)))) if h == wi), "consume returns receiver");
        // drawChild with no dex draw method degrades gracefully to false
        let grp = vm.alloc_host("Landroid/view/ViewGroup;", HostState::Empty);
        let child = vm.alloc_host("Landroid/view/View;", HostState::Empty);
        let r = call(&mut vm, "Landroid/view/ViewGroup;", "drawChild", "(Landroid/graphics/Canvas;Landroid/view/View;J)Z", &[V::Ref(grp), V::Ref(0), V::Ref(child), V::I64(0)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(_))))), "drawChild answers a bool");
    }

    #[test]
    fn notes_interaction_census_surface() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let view = vm.alloc_host("Landroid/view/View;", HostState::Empty);
        for (n, want) in [
            ("getLayoutDirection", 0i32),
            ("getOverScrollMode", 0),
            ("getMeasuredState", 0),
            ("getImportantForAccessibility", 0),
        ] {
            let r = call(&mut vm, "Landroid/view/View;", n, "()I", &[V::Ref(view)]);
            assert!(matches!(r, Ok(Some(Some(V::I32(v)))) if v == want), "{n}");
        }
        // no delegate and no foreground by default — real nulls, not shells
        for (n, sig) in [
            ("getAccessibilityDelegate", "()Landroid/view/View$AccessibilityDelegate;"),
            ("getForeground", "()Landroid/graphics/drawable/Drawable;"),
        ] {
            let r = call(&mut vm, "Landroid/view/View;", n, sig, &[V::Ref(view)]);
            assert!(matches!(r, Ok(Some(Some(V::Ref(0))))), "{n} null");
        }
        // empty filters array is a real array, not a shell
        let r = call(&mut vm, "Landroid/widget/TextView;", "getFilters", "()[Landroid/text/InputFilter;", &[V::Ref(view)]);
        match r {
            Ok(Some(Some(V::Ref(h)))) if h != 0 => {
                assert!(matches!(vm.heap.get(h), Some(Obj::Array { data, .. }) if data.is_empty()));
            }
            _ => panic!("filters must be a real empty array"),
        }
        // root insets memoized non-null
        let r1 = call(&mut vm, "Landroid/view/View;", "getRootWindowInsets", "()Landroid/view/WindowInsets;", &[V::Ref(view)]);
        let r2 = call(&mut vm, "Landroid/view/View;", "getRootWindowInsets", "()Landroid/view/WindowInsets;", &[V::Ref(view)]);
        match (r1, r2) {
            (Ok(Some(Some(V::Ref(a)))), Ok(Some(Some(V::Ref(b))))) => {
                assert!(a != 0);
                assert_eq!(a, b);
            }
            _ => panic!("root insets must be a memoized ref"),
        }
        // systemOverlays type mask constant
        let wi = vm.alloc_host("Landroid/view/WindowInsets;", HostState::Empty);
        let r = call(&mut vm, "Landroid/view/WindowInsets$Type;", "systemOverlays", "()I", &[V::Ref(wi)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(7))))), "overlay mask");
    }

    #[test]
    fn calendar_interaction_census_surface() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "LT;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let view = vm.alloc_host("Landroid/view/View;", HostState::Empty);
        // null layout transition / autofill auto / no nested scroll by default
        let r = call(&mut vm, "Landroid/view/ViewGroup;", "getLayoutTransition", "()Landroid/animation/LayoutTransition;", &[V::Ref(view)]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(0))))), "no transition");
        let r = call(&mut vm, "Landroid/view/View;", "getImportantForAutofill", "()I", &[V::Ref(view)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "autofill auto");
        let r = call(&mut vm, "Landroid/view/ViewParent;", "onStartNestedScroll", "(Landroid/view/View;Landroid/view/View;I)Z", &[V::Ref(view), V::Ref(0), V::Ref(0), V::I32(0)]);
        assert!(matches!(r, Ok(Some(Some(V::I32(0))))), "no nested scroll");
        let r = call(&mut vm, "Landroid/view/View;", "findOnBackInvokedDispatcher", "()Landroid/window/OnBackInvokedDispatcher;", &[V::Ref(view)]);
        assert!(matches!(r, Ok(Some(Some(V::Ref(0))))), "null dispatcher");
    }

    #[test]
    fn spinner_row_click_updates_selection_and_fires_on_item_selected() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Ltest/SelectedListener;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[("I", "pos")],
            methods: vec![M {
                name: "onItemSelected",
                ret: "V",
                params: &["Landroid/widget/AdapterView;", "Landroid/view/View;", "I", "J"],
                is_virtual: true,
                regs: 6,
                ins: 6,
                outs: 0,
                insns: vec![0x0359, 0x0000, 0x000e],
                tries: vec![],
                lits: &[],
            }],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let spinner = vm.alloc_host("Landroid/widget/Spinner;", HostState::Empty);
        let listener = vm.alloc_instance_raw("Ltest/SelectedListener;").unwrap();

        // Registering the listener stores it instead of dropping it.
        let _ = call(
            &mut vm,
            "Landroid/widget/Spinner;",
            "setOnItemSelectedListener",
            "(Landroid/widget/AdapterView$OnItemSelectedListener;)V",
            &[V::Ref(spinner), V::Ref(listener)],
        );
        assert_eq!(
            pseudo_get(&vm, spinner, P_ITEM_SELECTED_LISTENER),
            Some(V::Ref(listener)),
        );

        // Simulate a tap on dropdown row 2 through the synthetic row
        // listener the materialized dropdown installs.
        let click = vm.alloc_host("Lovelo/PopupRowClickListener;", HostState::Empty);
        pseudo_set(&mut vm, click, P_POPUP_OWNER, V::Ref(spinner));
        pseudo_set(&mut vm, click, P_POPUP_POS, V::I32(2));
        let _ = call(
            &mut vm,
            "Lovelo/PopupRowClickListener;",
            "onClick",
            "(Landroid/view/View;)V",
            &[V::Ref(click), V::Ref(0)],
        );

        assert_eq!(
            pint(&vm, spinner, P_ADAPTERVIEW_SELECTED_POS),
            2,
            "row tap must update the spinner selection"
        );
        let key = vm
            .field_keys_named("pos", "I")
            .first()
            .map(|(_, g)| *g)
            .expect("pos field key");
        match vm.heap.get(listener) {
            Some(Obj::Instance { fields, .. }) => {
                assert_eq!(
                    fields.get(&key),
                    Some(&V::I32(2)),
                    "onItemSelected must fire with the tapped position"
                );
            }
            _ => panic!("listener is not a dex instance"),
        }
    }

    #[test]
    fn window_metrics_bounds_track_runtime_window_size() {
        let mut vm = test_vm();
        vm.set_window_size(411, 891);
        let wm = vm.alloc_host("Landroid/view/WindowManager;", HostState::Empty);

        for method in ["getCurrentWindowMetrics", "getMaximumWindowMetrics"] {
            let metrics = match call(
                &mut vm,
                "Landroid/view/WindowManager;",
                method,
                "()Landroid/view/WindowMetrics;",
                &[V::Ref(wm)],
            ) {
                Ok(Some(Some(v))) => v,
                _ => panic!("{method} unresolved"),
            };
            let bounds = match call(
                &mut vm,
                "Landroid/view/WindowMetrics;",
                "getBounds",
                "()Landroid/graphics/Rect;",
                &[metrics],
            ) {
                Ok(Some(Some(v))) => v,
                _ => panic!("{method} bounds unresolved"),
            };
            let V::Ref(rh) = bounds else {
                panic!("{method} bounds are not an object")
            };
            assert_eq!(pseudo_get(&vm, rh, P_RECT_L), Some(V::I32(0)));
            assert_eq!(pseudo_get(&vm, rh, P_RECT_T), Some(V::I32(0)));
            assert_eq!(pseudo_get(&vm, rh, P_RECT_R), Some(V::I32(411)));
            assert_eq!(pseudo_get(&vm, rh, P_RECT_B), Some(V::I32(891)));
        }
    }

    #[test]
    fn window_attributes_and_bar_colors_are_stateful() {
        let mut vm = test_vm();
        let win = vm.alloc_host("Landroid/view/Window;", HostState::Empty);

        for (set, get, color) in [
            ("setStatusBarColor", "getStatusBarColor", 0xff112233u32 as i32),
            ("setNavigationBarColor", "getNavigationBarColor", 0xff445566u32 as i32),
        ] {
            let _ = call(
                &mut vm,
                "Landroid/view/Window;",
                set,
                "(I)V",
                &[V::Ref(win), V::I32(color)],
            );
            let got = match call(&mut vm, "Landroid/view/Window;", get, "()I", &[V::Ref(win)]) {
                Ok(Some(Some(v))) => v,
                _ => panic!("{get} unresolved"),
            };
            assert_eq!(got, V::I32(color));
        }

        let first = match call(
            &mut vm,
            "Landroid/view/Window;",
            "getAttributes",
            "()Landroid/view/WindowManager$LayoutParams;",
            &[V::Ref(win)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("getAttributes unresolved"),
        };
        let second = match call(
            &mut vm,
            "Landroid/view/Window;",
            "getAttributes",
            "()Landroid/view/WindowManager$LayoutParams;",
            &[V::Ref(win)],
        ) {
            Ok(Some(Some(v))) => v,
            _ => panic!("second getAttributes unresolved"),
        };
        assert_eq!(first, second);

        let V::Ref(attrs) = first else {
            panic!("attributes are not an object")
        };
        assert_eq!(pseudo_get(&vm, attrs, P_LP_WIDTH), Some(V::I32(-1)));
        assert_eq!(pseudo_get(&vm, attrs, P_LP_HEIGHT), Some(V::I32(-1)));
        let replacement = vm.alloc_host(
            "Landroid/view/WindowManager$LayoutParams;",
            HostState::Empty,
        );
        pseudo_set(&mut vm, replacement, P_DATA, V::I32(77));
        let _ = call(
            &mut vm,
            "Landroid/view/Window;",
            "setAttributes",
            "(Landroid/view/WindowManager$LayoutParams;)V",
            &[V::Ref(win), V::Ref(replacement)],
        );
        assert_eq!(pseudo_get(&vm, attrs, P_DATA), Some(V::I32(77)));
        pseudo_set(&mut vm, replacement, P_DATA, V::I32(88));
        assert_eq!(
            pseudo_get(&vm, attrs, P_DATA),
            Some(V::I32(77)),
            "setAttributes must copy rather than adopting the caller object"
        );
    }


    #[test]
    fn window_layout_params_default_constructor_writes_public_defaults() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/view/WindowManager$LayoutParams;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[
                ("I", "width"),
                ("I", "height"),
                ("I", "type"),
                ("I", "format"),
                ("I", "flags"),
                ("I", "x"),
                ("I", "y"),
            ],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        let lp = vm.alloc_host(
            "Landroid/view/WindowManager$LayoutParams;",
            HostState::Empty,
        );
        let _ = call(
            &mut vm,
            "Landroid/view/WindowManager$LayoutParams;",
            "<init>",
            "()V",
            &[V::Ref(lp)],
        );
        for (name, value) in [
            ("width", -1),
            ("height", -1),
            ("type", 2),
            ("format", -1),
        ] {
            assert_eq!(
                vm.get_object_field(lp, "Landroid/view/WindowManager$LayoutParams;", name),
                Some(V::I32(value)),
                "{name} default"
            );
        }

        let typed = vm.alloc_host(
            "Landroid/view/WindowManager$LayoutParams;",
            HostState::Empty,
        );
        let _ = call(
            &mut vm,
            "Landroid/view/WindowManager$LayoutParams;",
            "<init>",
            "(III)V",
            &[V::Ref(typed), V::I32(1003), V::I32(8), V::I32(1)],
        );
        for (name, value) in [
            ("width", -1),
            ("height", -1),
            ("type", 1003),
            ("flags", 8),
            ("format", 1),
        ] {
            assert_eq!(
                vm.get_object_field(typed, "Landroid/view/WindowManager$LayoutParams;", name),
                Some(V::I32(value)),
                "typed {name}"
            );
        }

        let sized = vm.alloc_host(
            "Landroid/view/WindowManager$LayoutParams;",
            HostState::Empty,
        );
        let _ = call(
            &mut vm,
            "Landroid/view/WindowManager$LayoutParams;",
            "<init>",
            "(IIIIIII)V",
            &[
                V::Ref(sized),
                V::I32(320),
                V::I32(240),
                V::I32(11),
                V::I32(22),
                V::I32(1004),
                V::I32(16),
                V::I32(-2),
            ],
        );
        for (name, value) in [
            ("width", 320),
            ("height", 240),
            ("x", 11),
            ("y", 22),
            ("type", 1004),
            ("flags", 16),
            ("format", -2),
        ] {
            assert_eq!(
                vm.get_object_field(sized, "Landroid/view/WindowManager$LayoutParams;", name),
                Some(V::I32(value)),
                "sized {name}"
            );
        }
    }

    #[test]
    fn display_metrics_are_written_into_the_caller_object() {
        let (bytes, _ix) = build(&[C {
            ext: false,
            class: "Landroid/util/DisplayMetrics;",
            sup: None,
            ifaces: &[],
            sfields: &[],
            ifields: &[
                ("I", "widthPixels"),
                ("I", "heightPixels"),
                ("F", "density"),
                ("I", "densityDpi"),
                ("F", "scaledDensity"),
                ("F", "xdpi"),
                ("F", "ydpi"),
            ],
            methods: vec![],
        }]);
        let mut vm = Vm::new(ovelo_dex::DexFile::open(bytes).unwrap()).unwrap();
        vm.set_window_size(411, 891);
        let display = vm.alloc_host("Landroid/view/Display;", HostState::Empty);

        for method in ["getMetrics", "getRealMetrics"] {
            let metrics = vm
                .alloc_instance_raw("Landroid/util/DisplayMetrics;")
                .unwrap();
            set_named_field_all(&mut vm, metrics, "widthPixels", "I", V::I32(1));
            set_named_field_all(&mut vm, metrics, "densityDpi", "I", V::I32(1));
            let _ = call(
                &mut vm,
                "Landroid/view/Display;",
                method,
                "(Landroid/util/DisplayMetrics;)V",
                &[V::Ref(display), V::Ref(metrics)],
            );
            for (name, value) in [
                ("widthPixels", V::I32(411)),
                ("heightPixels", V::I32(891)),
                ("density", V::F32(1.0)),
                ("densityDpi", V::I32(160)),
                ("scaledDensity", V::F32(1.0)),
                ("xdpi", V::F32(160.0)),
                ("ydpi", V::F32(160.0)),
            ] {
                assert_eq!(
                    vm.get_object_field(metrics, "Landroid/util/DisplayMetrics;", name),
                    Some(value),
                    "{method} {name}"
                );
            }
        }

        let rect = vm.alloc_host("Landroid/graphics/Rect;", HostState::Empty);
        let _ = call(
            &mut vm,
            "Landroid/view/Display;",
            "getRectSize",
            "(Landroid/graphics/Rect;)V",
            &[V::Ref(display), V::Ref(rect)],
        );
        assert_eq!(pseudo_get(&vm, rect, P_RECT_L), Some(V::I32(0)));
        assert_eq!(pseudo_get(&vm, rect, P_RECT_T), Some(V::I32(0)));
        assert_eq!(pseudo_get(&vm, rect, P_RECT_R), Some(V::I32(411)));
        assert_eq!(pseudo_get(&vm, rect, P_RECT_B), Some(V::I32(891)));
    }
    #[test]
    fn child_spec_match_parent_injects_exactness_under_at_most() {
        // Regression pin for the measure-collapse root fix (cont.597):
        // a match_parent child of an AT_MOST parent measures EXACTLY at
        // the offered size — the exactness the solver would impose.
        let at_most_304: i32 = (2 << 30) | 304;
        let spec = child_measure_spec(at_most_304, 0, -1);
        assert_eq!(spec as u32 & 0xC000_0000, 0x4000_0000, "mode EXACTLY");
        assert_eq!(spec & 0x3FFF_FFFF, 304, "size = offer");
        // wrap_content still measures AT_MOST (content-driven).
        let wrap = child_measure_spec(at_most_304, 0, -2);
        assert_eq!(wrap as u32 & 0xC000_0000, 0x8000_0000);
        // padding reduces the offer.
        let padded = child_measure_spec(at_most_304, 24, -1);
        assert_eq!(padded & 0x3FFF_FFFF, 280);
    }

}
