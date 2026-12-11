package mail

import (
	"bytes"
	"fmt"
	"text/template"
	"time"
)

// Kinds, as mail_outbox_kind_check.
const (
	KindWelcome          = "welcome"
	KindNewSignIn        = "new_sign_in"
	KindMachineSignedOut = "machine_signed_out"
	KindRetention30d     = "retention_30d"
	KindRetention7d      = "retention_7d"
	KindConsentWithdrawn = "consent_withdrawn"
	KindSyncReset        = "sync_reset"
	KindFirstUpload      = "first_upload"
	KindPolicyChanged    = "policy_changed"
	KindRelease          = "release"
)

// PolicyURL is HaryX's privacy policy, the page the apps' consent text links to.
const PolicyURL = "https://www.wecoap.com/en/privacy-policy/"

// vietnam is the zone times are written in: HaryX's users and servers are in Vietnam. A fixed
// zone needs no tzdata in the image, and Vietnam has no daylight saving.
var vietnam = time.FixedZone("ICT", 7*60*60)

// Facts is what a mail can name. Fields a kind does not use are empty.
type Facts struct {
	Platform string    // the web platform's URL, ending in "/"
	Machine  string    // the machine's name; "" when HaryX does not know it
	OS       string    // "macos", "windows", "linux" or ""
	At       time.Time // when it happened
	DeleteOn time.Time // when the idle account will be deleted
	Purpose  string    // the consent withdrawn: "sync", "machines" or "mail_releases"
	// Source is where it was done: a consent source (cli, macos, windows, web, sso), or for a sync
	// reset "web" or "app" (an app or the CLI).
	Source      string
	Version     string // the privacy policy version now in force
	Tag         string // the release, such as "v0.3.16"
	ReleaseURL  string // its release notes; "" when unknown
	Unsubscribe string // the one-click unsubscribe URL of an opt-in mail
}

var purposeNames = map[string]map[string]string{
	"vi": {"sync": "Đồng bộ", "machines": "Hiện máy trên HaryX web", "mail_releases": "Thư phiên bản mới"},
	"en": {"sync": "Sync", "machines": "Show your machines on HaryX web", "mail_releases": "Release mail"},
}

var sourceNames = map[string]map[string]string{
	"vi": {
		"cli": "từ CLI HaryX", "macos": "từ ứng dụng HaryX trên macOS", "windows": "từ ứng dụng HaryX trên Windows",
		"web": "trên HaryX web", "sso": "khi đăng nhập WeCoAp", "mail": "bằng liên kết huỷ đăng ký trong thư",
	},
	"en": {
		"cli": "from the HaryX CLI", "macos": "from the HaryX app on macOS", "windows": "from the HaryX app on Windows",
		"web": "on HaryX web", "sso": "while signing in to WeCoAp", "mail": "with the unsubscribe link in a mail",
	},
}

// PurposeIn is the consent's name in locale, as the apps show it.
func (f Facts) PurposeIn(locale string) string { return purposeNames[locale][f.Purpose] }

// SourceIn says where the consent was withdrawn, in locale ("" when unknown).
func (f Facts) SourceIn(locale string) string { return sourceNames[locale][f.Source] }

func (f Facts) OSName() string {
	return map[string]string{"macos": "macOS", "windows": "Windows", "linux": "Linux"}[f.OS]
}

func (f Facts) AtText() string { return f.At.In(vietnam).Format("15:04 02/01/2006") }

func (f Facts) DeleteOnText() string { return f.DeleteOn.In(vietnam).Format("02/01/2006") }

type text struct{ subject, body string }

// messages are the mails, by kind and then locale. Bodies are text/template over Facts.
var messages = map[string]map[string]text{
	KindWelcome: {
		"vi": {"Chào mừng bạn đến với HaryX", `Chào bạn,

Tài khoản WeCoAp ID của bạn vừa đăng nhập HaryX lần đầu.

Bạn có thể xem máy, tài khoản và mức sử dụng của mình tại:
{{.Platform}}

Nếu không phải bạn, hãy đổi mật khẩu WeCoAp ID ngay.

HaryX`},
		"en": {"Welcome to HaryX", `Hi,

Your WeCoAp ID just signed in to HaryX for the first time.

You can see your machines, accounts and usage at:
{{.Platform}}

If this wasn't you, change your WeCoAp ID password now.

HaryX`},
	},
	KindNewSignIn: {
		"vi": {"Có lượt đăng nhập HaryX mới", `Chào bạn,

{{if .Machine}}Máy "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}}{{else}}Một ứng dụng hoặc CLI HaryX mới{{end}} vừa đăng nhập vào HaryX bằng tài khoản của bạn lúc {{.AtText}} (giờ Việt Nam).

Nếu là bạn, bạn không cần làm gì.
Nếu không phải bạn, hãy đăng xuất máy đó và đổi mật khẩu WeCoAp ID:
{{.Platform}}#machines

HaryX`},
		"en": {"New sign-in to HaryX", `Hi,

{{if .Machine}}The machine "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}}{{else}}A new HaryX app or CLI{{end}} signed in to HaryX with your account at {{.AtText}} (Vietnam time).

If this was you, there's nothing to do.
If it wasn't, sign that machine out and change your WeCoAp ID password:
{{.Platform}}#machines

HaryX`},
	},
	KindMachineSignedOut: {
		"vi": {"Một máy đã bị đăng xuất khỏi HaryX", `Chào bạn,

Máy "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}} đã bị đăng xuất khỏi HaryX từ trang web lúc {{.AtText}} (giờ Việt Nam).

Nếu không phải bạn làm, hãy đổi mật khẩu WeCoAp ID ngay và kiểm tra các máy còn lại:
{{.Platform}}#machines

HaryX`},
		"en": {"A machine was signed out of HaryX", `Hi,

The machine "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}} was signed out of HaryX from the web at {{.AtText}} (Vietnam time).

If you didn't do this, change your WeCoAp ID password now and check your other machines:
{{.Platform}}#machines

HaryX`},
	},
	KindRetention30d: {
		"vi": {"Dữ liệu HaryX của bạn sẽ bị xoá sau 30 ngày", retentionVI},
		"en": {"Your HaryX data will be deleted in 30 days", retentionEN},
	},
	KindRetention7d: {
		"vi": {"Dữ liệu HaryX của bạn sẽ bị xoá sau 7 ngày", retentionVI},
		"en": {"Your HaryX data will be deleted in 7 days", retentionEN},
	},
	KindConsentWithdrawn: {
		"vi": {"Bạn đã rút lại một sự đồng ý trong HaryX", `Chào bạn,

Bạn đã rút lại sự đồng ý "{{.PurposeIn "vi"}}" {{.SourceIn "vi"}} lúc {{.AtText}} (giờ Việt Nam).

{{if eq .Purpose "sync"}}HaryX đã xoá bản sao dữ liệu đồng bộ của bạn trên máy chủ: cài đặt, tài khoản, thông tin đăng nhập, tệp thiết lập và mức sử dụng. Dữ liệu trên từng máy vẫn còn.{{else if eq .Purpose "machines"}}HaryX đã xoá danh sách máy của bạn trên HaryX web. Đăng nhập và đồng bộ không bị ảnh hưởng.{{else}}HaryX sẽ không gửi thư về phiên bản mới cho bạn nữa.{{end}}

HaryX vẫn giữ lịch sử các lần đồng ý và rút lại làm bằng chứng. Xem hoặc thay đổi lựa chọn của bạn:
{{.Platform}}#privacy

Nếu không phải bạn làm, hãy đổi mật khẩu WeCoAp ID ngay.

HaryX`},
		"en": {"You withdrew a HaryX consent", `Hi,

You withdrew your consent to "{{.PurposeIn "en"}}" {{.SourceIn "en"}} at {{.AtText}} (Vietnam time).

{{if eq .Purpose "sync"}}HaryX deleted its server copy of your synced data: settings, accounts, credentials, setup profiles and usage. What is on each machine stays.{{else if eq .Purpose "machines"}}HaryX deleted your machine list from HaryX web. Sign-in and sync are not affected.{{else}}HaryX will no longer email you about new versions.{{end}}

HaryX keeps the record of each grant and withdrawal as proof. See or change your choices:
{{.Platform}}#privacy

If you didn't do this, change your WeCoAp ID password now.

HaryX`},
	},
	KindSyncReset: {
		"vi": {"Dữ liệu đồng bộ HaryX của bạn đã bị xoá", `Chào bạn,

{{if .Machine}}Máy "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}}{{else if eq .Source "web"}}HaryX web{{else}}Một ứng dụng hoặc CLI HaryX{{end}} vừa đặt lại đồng bộ lúc {{.AtText}} (giờ Việt Nam): HaryX đã xoá toàn bộ dữ liệu đồng bộ của bạn trên máy chủ. Dữ liệu trên từng máy vẫn còn; lần mở khoá tới sẽ đặt cụm mật khẩu đồng bộ mới.

Nếu không phải bạn làm, hãy đăng xuất máy đó và đổi mật khẩu WeCoAp ID:
{{.Platform}}#machines

HaryX`},
		"en": {"Your HaryX sync data was deleted", `Hi,

{{if .Machine}}The machine "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}}{{else if eq .Source "web"}}HaryX web{{else}}A HaryX app or CLI{{end}} reset sync at {{.AtText}} (Vietnam time): HaryX deleted all your synced data from its server. What is on each machine stays; the next unlock sets a new sync passphrase.

If you didn't do this, sign that machine out and change your WeCoAp ID password:
{{.Platform}}#machines

HaryX`},
	},
	KindFirstUpload: {
		"vi": {"Một máy vừa tải dữ liệu đồng bộ lên HaryX", `Chào bạn,

{{if .Machine}}Máy "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}}{{else}}Một ứng dụng hoặc CLI HaryX{{end}} vừa tải lên dữ liệu được bảo vệ bằng cụm mật khẩu đồng bộ của bạn lúc {{.AtText}} (giờ Việt Nam). Đây là lần tải lên đầu tiên của lượt đăng nhập đó.

Nếu là bạn, bạn không cần làm gì.
Nếu không phải bạn, ai đó có cả tài khoản lẫn cụm mật khẩu đồng bộ của bạn: hãy đăng xuất máy đó, đổi mật khẩu WeCoAp ID và đổi cụm mật khẩu đồng bộ:
{{.Platform}}#machines

HaryX`},
		"en": {"A machine uploaded sync data to HaryX", `Hi,

{{if .Machine}}The machine "{{.Machine}}"{{if .OSName}} ({{.OSName}}){{end}}{{else}}A HaryX app or CLI{{end}} just uploaded data protected by your sync passphrase, at {{.AtText}} (Vietnam time). It is the first upload of that sign-in.

If this was you, there's nothing to do.
If it wasn't, someone has both your account and your sync passphrase: sign that machine out, then change your WeCoAp ID password and your sync passphrase:
{{.Platform}}#machines

HaryX`},
	},
	KindPolicyChanged: {
		"vi": {"Chính sách quyền riêng tư của HaryX đã thay đổi", `Chào bạn,

HaryX đã cập nhật chính sách quyền riêng tư (phiên bản {{.Version}}). Các lựa chọn đồng ý của bạn giữ nguyên, và bạn không cần làm gì.

Đọc chính sách:
` + PolicyURL + `

Xem, rút lại sự đồng ý hoặc tải dữ liệu của bạn về:
{{.Platform}}#privacy

HaryX`},
		"en": {"HaryX's privacy policy changed", `Hi,

HaryX updated its privacy policy (version {{.Version}}). Your consents stay as they are, and there's nothing you need to do.

Read the policy:
` + PolicyURL + `

See or withdraw your consents, or download your data:
{{.Platform}}#privacy

HaryX`},
	},
	KindRelease: {
		"vi": {"Đã có phiên bản HaryX mới", `Chào bạn,

HaryX {{.Tag}} đã phát hành.{{if .ReleaseURL}} Xem những gì thay đổi:
{{.ReleaseURL}}{{end}}

Ứng dụng và CLI HaryX sẽ báo khi có bản cập nhật.

Bạn nhận thư này vì đã bật "Thư phiên bản mới". Huỷ đăng ký chỉ với một cú nhấp:
{{.Unsubscribe}}
hoặc tắt tại {{.Platform}}#privacy

HaryX`},
		"en": {"A new version of HaryX is out", `Hi,

HaryX {{.Tag}} is out.{{if .ReleaseURL}} See what changed:
{{.ReleaseURL}}{{end}}

The HaryX apps and CLI tell you when an update is ready.

You get this mail because you turned on "Release mail". Unsubscribe in one click:
{{.Unsubscribe}}
or turn it off at {{.Platform}}#privacy

HaryX`},
	},
}

const retentionVI = `Chào bạn,

Tài khoản của bạn chưa dùng HaryX gần một năm. HaryX xoá dữ liệu của tài khoản không hoạt động sau 365 ngày, nên vào ngày {{.DeleteOnText}} HaryX sẽ xoá các máy, dữ liệu đồng bộ và lựa chọn đồng ý của bạn. Tài khoản WeCoAp ID không bị xoá.

Để giữ dữ liệu, chỉ cần đăng nhập một lần trước ngày đó, từ ứng dụng, CLI hoặc trang web:
{{.Platform}}

Muốn tải dữ liệu về trước: {{.Platform}}#privacy

HaryX`

const retentionEN = `Hi,

Your account hasn't used HaryX for almost a year. HaryX deletes the data of accounts idle for 365 days, so on {{.DeleteOnText}} it will delete your machines, synced data and consents. Your WeCoAp ID itself is not deleted.

To keep your data, sign in once before then, from the app, the CLI or the web:
{{.Platform}}

To download your data first: {{.Platform}}#privacy

HaryX`

var templates = func() map[string]map[string]*template.Template {
	out := map[string]map[string]*template.Template{}
	for kind, byLocale := range messages {
		out[kind] = map[string]*template.Template{}
		for locale, t := range byLocale {
			out[kind][locale] = template.Must(template.New(kind + "." + locale).Option("missingkey=error").Parse(t.body))
		}
	}
	return out
}()

// Render writes the mail of kind in locale ("en", else Vietnamese) to address.
func Render(kind, locale, address string, f Facts) (Message, error) {
	byLocale, ok := messages[kind]
	if !ok {
		return Message{}, fmt.Errorf("unknown mail kind %q", kind)
	}
	if locale != "en" {
		locale = "vi"
	}
	var body bytes.Buffer
	if err := templates[kind][locale].Execute(&body, f); err != nil {
		return Message{}, fmt.Errorf("render %s.%s: %w", kind, locale, err)
	}
	return Message{To: address, Subject: byLocale[locale].subject, Body: body.String()}, nil
}
