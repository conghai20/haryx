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
)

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
}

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
