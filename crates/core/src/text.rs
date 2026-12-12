//! Every UI string, per language. A missing translation is a compile error.
//! Also compiled into the settings app (`crates/settings`).
//!
//! Not translated: the app name, parse errors of the settings file and OS errors.

use config::Language;
use platform::FormLabels;

/// Strings ending in ": " are prefixes of an error message.
pub struct Text {
    // Resident app: tray menu and balloons.
    pub pause: &'static str,
    pub resume: &'static str,
    pub open_settings: &'static str,
    pub send_test: &'static str,
    pub autostart: &'static str,
    pub exit: &'static str,
    pub test_notification: &'static str,
    pub unsupported_windows: &'static str,
    pub cannot_create_settings: &'static str,
    pub using_defaults: &'static str,
    pub not_applied: &'static str,
    pub watch_lost: &'static str,
    pub cannot_watch: &'static str,
    // Settings app.
    pub title: &'static str,
    pub primary: &'static str,
    pub cursor: &'static str,
    pub foreground: &'static str,
    /// Followed by the display number.
    pub display: &'static str,
    /// Follows the display number.
    pub not_connected: &'static str,
    pub offset_x_name: &'static str,
    pub offset_y_name: &'static str,
    /// Follows the offset name.
    pub enter_offset: &'static str,
    pub choose_position: &'static str,
    pub choose_monitor: &'static str,
    pub no_monitor: &'static str,
    pub saved: &'static str,
    pub not_saved: &'static str,
    pub file_error: &'static str,
    pub form: FormLabels,
}

/// `ui_langid` is the Windows display language, used for `Language::Auto`.
pub fn text(language: Language, ui_langid: u16) -> &'static Text {
    match language {
        Language::En => &EN,
        Language::Ko => &KO,
        Language::Ja => &JA,
        // The low 10 bits are the primary language (0x12 Korean, 0x11 Japanese).
        Language::Auto => match ui_langid & 0x3ff {
            0x12 => &KO,
            0x11 => &JA,
            _ => &EN,
        },
    }
}

static EN: Text = Text {
    pause: "Pause",
    resume: "Resume",
    open_settings: "Open settings",
    send_test: "Send test notification",
    autostart: "Start with Windows",
    exit: "Exit",
    test_notification: "This is a test notification.",
    unsupported_windows: "This Windows version is not supported: toasts are not moved.",
    cannot_create_settings: "Cannot create the settings file: ",
    using_defaults: "Settings error, using defaults: ",
    not_applied: "Settings not applied, keeping the previous ones: ",
    watch_lost: "Stopped watching the settings folder: restart to apply changes.",
    cannot_watch: "Cannot watch the settings folder: restart to apply changes.",
    title: "custom-windows-message settings",
    primary: "Primary",
    cursor: "Mouse cursor",
    foreground: "Foreground window",
    display: "Display ",
    not_connected: " (not connected)",
    offset_x_name: "Offset X",
    offset_y_name: "Offset Y",
    enter_offset: ": enter a whole number from -10000 to 10000.",
    choose_position: "Choose a position.",
    choose_monitor: "Choose a monitor.",
    no_monitor: "No monitor found.",
    saved: "Saved.",
    not_saved: "Not saved: ",
    file_error: "Settings file error, showing defaults (Save replaces it if it can be read): ",
    form: FormLabels {
        enabled: "&Enabled",
        position: "Position",
        anchors: [
            "Top left",
            "Top center",
            "Top right",
            "Middle left",
            "Middle center",
            "Middle right",
            "Bottom left",
            "Bottom center",
            "Bottom right",
        ],
        offset_x: "Offset &X",
        offset_y: "Offset &Y",
        monitor: "&Monitor",
        preview: "&Preview",
        test: "&Test notification",
        save: "&Save",
        close: "Close",
        close_preview: "Click the preview to close it.",
    },
};

static KO: Text = Text {
    pause: "일시 중지",
    resume: "다시 시작",
    open_settings: "설정 열기",
    send_test: "테스트 알림 보내기",
    autostart: "Windows 시작 시 실행",
    exit: "종료",
    test_notification: "테스트 알림입니다.",
    unsupported_windows: "지원하지 않는 Windows 버전이라 알림을 옮기지 않습니다.",
    cannot_create_settings: "설정 파일을 만들 수 없습니다: ",
    using_defaults: "설정 오류로 기본값을 사용합니다: ",
    not_applied: "새 설정을 적용하지 않고 이전 설정을 유지합니다: ",
    watch_lost: "설정 폴더 감시가 중단되었습니다. 변경을 적용하려면 다시 시작하세요.",
    cannot_watch: "설정 폴더를 감시할 수 없습니다. 변경을 적용하려면 다시 시작하세요.",
    title: "custom-windows-message 설정",
    primary: "주 모니터",
    cursor: "마우스 커서가 있는 모니터",
    foreground: "활성 창이 있는 모니터",
    display: "디스플레이 ",
    not_connected: " (연결 안 됨)",
    offset_x_name: "X 오프셋",
    offset_y_name: "Y 오프셋",
    enter_offset: ": -10000에서 10000 사이의 정수를 입력하세요.",
    choose_position: "위치를 선택하세요.",
    choose_monitor: "모니터를 선택하세요.",
    no_monitor: "모니터를 찾을 수 없습니다.",
    saved: "저장했습니다.",
    not_saved: "저장하지 못했습니다: ",
    file_error: "설정 파일 오류로 기본값을 표시합니다 (읽을 수 있는 파일이면 저장 시 덮어씁니다): ",
    form: FormLabels {
        enabled: "사용(&E)",
        position: "위치",
        anchors: [
            "왼쪽 위",
            "위쪽 가운데",
            "오른쪽 위",
            "왼쪽 가운데",
            "정가운데",
            "오른쪽 가운데",
            "왼쪽 아래",
            "아래쪽 가운데",
            "오른쪽 아래",
        ],
        offset_x: "X 오프셋(&X)",
        offset_y: "Y 오프셋(&Y)",
        monitor: "모니터(&M)",
        preview: "미리 보기(&P)",
        test: "테스트 알림(&T)",
        save: "저장(&S)",
        close: "닫기",
        close_preview: "미리 보기 창을 클릭하면 닫힙니다.",
    },
};

static JA: Text = Text {
    pause: "一時停止",
    resume: "再開",
    open_settings: "設定を開く",
    send_test: "テスト通知を送信",
    autostart: "Windows の起動時に実行",
    exit: "終了",
    test_notification: "これはテスト通知です。",
    unsupported_windows: "この Windows のバージョンには対応していないため、通知は移動しません。",
    cannot_create_settings: "設定ファイルを作成できません: ",
    using_defaults: "設定にエラーがあるため、既定値を使います: ",
    not_applied: "新しい設定は適用せず、以前の設定を維持します: ",
    watch_lost: "設定フォルダーの監視が停止しました。変更を反映するには再起動してください。",
    cannot_watch: "設定フォルダーを監視できません。変更を反映するには再起動してください。",
    title: "custom-windows-message の設定",
    primary: "メイン モニター",
    cursor: "マウス カーソルのあるモニター",
    foreground: "作業中のウィンドウのモニター",
    display: "ディスプレイ ",
    not_connected: " (未接続)",
    offset_x_name: "X オフセット",
    offset_y_name: "Y オフセット",
    enter_offset: ": -10000 から 10000 までの整数を入力してください。",
    choose_position: "位置を選択してください。",
    choose_monitor: "モニターを選択してください。",
    no_monitor: "モニターが見つかりません。",
    saved: "保存しました。",
    not_saved: "保存できませんでした: ",
    file_error: "設定ファイルにエラーがあるため、既定値を表示します (読み取れるファイルは保存時に上書きされます): ",
    form: FormLabels {
        enabled: "有効(&E)",
        position: "位置",
        anchors: [
            "左上",
            "上中央",
            "右上",
            "左中央",
            "中央",
            "右中央",
            "左下",
            "下中央",
            "右下",
        ],
        offset_x: "X オフセット(&X)",
        offset_y: "Y オフセット(&Y)",
        monitor: "モニター(&M)",
        preview: "プレビュー(&P)",
        test: "テスト通知(&T)",
        save: "保存(&S)",
        close: "閉じる",
        close_preview: "プレビューをクリックすると閉じます。",
    },
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_language_wins_and_auto_follows_windows() {
        let title = |language, langid| text(language, langid).title;
        // ko-KR, ja-JP, en-US, zh-CN.
        for (langid, want) in [(0x0412, &KO), (0x0411, &JA), (0x0409, &EN), (0x0804, &EN)] {
            assert_eq!(title(Language::Auto, langid), want.title, "{langid:#x}");
        }
        assert_eq!(title(Language::En, 0x0412), EN.title);
        assert_eq!(title(Language::Ko, 0x0409), KO.title);
        assert_eq!(title(Language::Ja, 0x0409), JA.title);
    }

    #[test]
    fn mnemonics_are_the_same_in_every_language_and_do_not_clash() {
        let mnemonics = |t: &Text| {
            let f = &t.form;
            [
                f.enabled, f.offset_x, f.offset_y, f.monitor, f.preview, f.test, f.save, f.close,
            ]
            .map(|label| {
                label
                    .split_once('&')
                    .and_then(|(_, rest)| rest.chars().next())
            })
        };
        let want = mnemonics(&EN);
        assert_eq!(mnemonics(&KO), want);
        assert_eq!(mnemonics(&JA), want);
        for (index, key) in want.iter().enumerate() {
            assert!(key.is_none() || !want[index + 1..].contains(key), "{key:?}");
        }
    }
}
