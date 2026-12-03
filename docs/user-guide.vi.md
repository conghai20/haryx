# Hướng dẫn sử dụng HaryX

HaryX là trung tâm điều khiển cho các tài khoản Claude Code của bạn: xem mức sử dụng 5 giờ và hàng
tuần của từng tài khoản, chọn tài khoản Claude Code đang đăng nhập, đăng nhập lại tài khoản hết hạn,
chạy Claude bằng một tài khoản cụ thể theo thư mục hoặc theo cửa sổ terminal, và mang cấu hình Claude
Code (skills, hooks, MCP servers, plugins, lịch sử) từ máy này sang máy khác.

HaryX gồm bốn phần, dùng chung một dữ liệu:

| Phần | Dùng để | Chạy trên |
|---|---|---|
| **`haryx`** (CLI) | Mọi chức năng, gõ lệnh trong terminal | macOS, Linux, Windows |
| **HaryX cho macOS** | App trên thanh menu + bảng điều khiển (Dashboard) | macOS 26+, Apple silicon |
| **HaryX cho Windows** | App ở khay hệ thống (tray) + Dashboard | Windows 10 22H2 / 11, x64 hoặc ARM64 |
| **HaryX web** | Xem tài khoản, mức dùng, profile, máy, nhóm từ trình duyệt | [haryx.wecoap.com/platform](https://haryx.wecoap.com/platform/) |

Hai app desktop đều điều khiển cùng một CLI `haryx` bên trong, nên mọi thao tác trên app đều có lệnh
tương ứng trong terminal.

---

## 1. Lưu ý trước khi dùng

HaryX là dự án độc lập, không do Anthropic phát triển hay hỗ trợ.

- **Chỉ dùng với tài khoản của chính bạn.** Không chia sẻ đăng nhập, không để người khác dùng tài
  khoản của bạn qua HaryX.
- **HaryX không gửi yêu cầu nào tới model.** Nó chỉ lưu thông tin đăng nhập Claude Code trên máy bạn,
  đọc mức sử dụng, và chọn tài khoản mà Claude Code chính thức sẽ dùng.
- **Giới hạn gói vẫn áp dụng.** Tự động chuyển tài khoản (auto-switch) tắt mặc định. Đừng dùng nó để
  vượt quá mức gói cho phép.
- **Chỉ chạy một công cụ chuyển tài khoản.** Refresh token của Claude xoay vòng: nếu cswap và haryx
  (hoặc hai máy) cùng giữ một đăng nhập, lần gia hạn của bên này sẽ đăng xuất bên kia ("re-login
  needed"). Nếu đang dùng cswap, chuyển sang bằng `haryx ai import --from-cswap` rồi ngừng dùng cswap.

Đọc thêm: [Consumer Terms](https://www.anthropic.com/legal/consumer-terms),
[Usage Policy](https://www.anthropic.com/legal/aup).

---

## 2. Cài đặt

### macOS (app + CLI)

Mở Terminal và chạy:

```sh
curl -fsSL https://raw.githubusercontent.com/conghai20/haryx/main/scripts/install.sh | sh
```

Script tải DMG mới nhất, kiểm tra SHA-256, cài `HaryX.app` vào `/Applications` và mở app.

Cách khác:

- **Homebrew:**
  ```sh
  brew trust conghai20/tap
  brew install --cask conghai20/tap/haryx
  ```
- **DMG:** tải `HaryX-<version>.dmg` từ [GitHub Releases](https://github.com/conghai20/haryx/releases),
  kéo HaryX vào Applications.

App chưa được notarize, nên lần mở đầu tiên (khi cài bằng DMG hoặc Homebrew) macOS sẽ chặn. Vào
**System Settings › Privacy & Security** và bấm **Open Anyway**, hoặc chạy
`xattr -dr com.apple.quarantine /Applications/HaryX.app`.

Lần mở đầu, app đề nghị cài lệnh `haryx` vào `/usr/local/bin` (cần mật khẩu) hoặc `~/.local/bin`.
Có thể làm lại sau trong **Preferences › Terminal command**. Lệnh này trỏ vào bên trong app, nên cập
nhật app là cập nhật luôn lệnh.

### Windows (app + CLI)

Mở PowerShell và chạy:

```powershell
irm https://raw.githubusercontent.com/conghai20/haryx/main/scripts/install.ps1 | iex
```

Script cài HaryX cho user hiện tại (không cần quyền admin) và khởi động app ở khay hệ thống.

Nếu tải file `HaryX-<version>-x64-setup.exe` (hoặc `-arm64-setup.exe`) bằng trình duyệt, SmartScreen
sẽ cảnh báo vì bộ cài chưa ký số: bấm **More info › Run anyway**.

App Windows dùng bản `haryx` riêng của nó và **không** thêm vào PATH. Muốn dùng `haryx` trong terminal,
cài thêm bản CLI (xem bên dưới).

### Chỉ CLI (macOS, Linux, Windows)

Chọn một trong các cách:

```sh
brew trust conghai20/tap && brew install conghai20/tap/haryx   # macOS, Linux
npm install --global @conghai20/haryx
pipx install haryx
cargo install --locked haryx
```

### Cập nhật

Cả hai app kiểm tra bản mới mỗi ngày một lần và báo "HaryX X is available" trên menu bar / tray.
Trong **About & Updates** chọn: tự cài (tải ngầm, cài khi thoát), chỉ thông báo (mặc định), hoặc chỉ
khi bạn bấm kiểm tra. CLI cài riêng thì cập nhật bằng `haryx upgrade`.

### Dữ liệu được lưu ở đâu

| Hệ điều hành | Thư mục |
|---|---|
| macOS | `~/Library/Application Support/HaryX` |
| Linux | `$XDG_DATA_HOME/haryx` |
| Windows | `%LOCALAPPDATA%\haryx` |

Đặt biến `HARYX_HOME` để dùng thư mục khác.

---

## 3. Bắt đầu nhanh

Yêu cầu: đã cài Claude Code và đã đăng nhập ít nhất một tài khoản. Kiểm tra bằng `haryx ai doctor`.

1. **Thêm tài khoản đang đăng nhập:** `haryx ai add`
   (trong app: lần đầu mở app sẽ gợi ý thêm tài khoản hiện tại).
2. **Thêm tài khoản khác:** `haryx ai login` — mở trình duyệt để đăng nhập, tài khoản đang dùng vẫn
   giữ nguyên. Trong app: nút **+** / **Sign In New Account**.
3. **Xem mức dùng:** `haryx ai list` — mỗi tài khoản kèm % của cửa sổ 5 giờ và % hàng tuần.
4. **Chuyển tài khoản:** `haryx ai switch 2` (số thứ tự, email hoặc alias). Trong app: nút **Switch**
   trên tài khoản.

Các lệnh hay dùng:

```sh
haryx ai switch --strategy best    # chuyển sang tài khoản còn nhiều quota nhất
haryx ai run 2 -- --resume         # chạy Claude bằng tài khoản 2, chỉ trong terminal này
haryx ai map 2                     # thư mục hiện tại luôn chạy bằng tài khoản 2
haryx ai login 3                   # sửa lỗi "re-login needed" cho tài khoản 3
haryx ai alias 2 work              # đặt tên ngắn "work" cho tài khoản 2
haryx ai auto                      # bật tự động chuyển khi chạm ngưỡng (tùy chọn)
haryx                              # mở dashboard trong terminal (TUI)
haryx ai help                      # xem mọi lệnh
```

---

## 4. App macOS

### Thanh menu

Biểu tượng trên thanh menu là linh vật (mascot) của tài khoản đang dùng, kèm % sử dụng 5 giờ.
Linh vật đổi trạng thái:

| Trạng thái | Ý nghĩa |
|---|---|
| Thở, chớp mắt | Đang rảnh |
| Đi bộ | Có phiên Claude đang chạy bằng tài khoản này |
| Đổ mồ hôi | Đã dùng ≥ 90% quota |
| Ngủ | Tài khoản bị tắt (disabled) |
| Lỗi | Cần đăng nhập lại |

Bấm vào biểu tượng để mở bảng nhanh (panel):

- danh sách tài khoản với thanh mức dùng;
- **Switch** (best / next / next-available), bật/tắt **Auto-switch**, **Refresh**;
- **+** để đăng nhập tài khoản mới;
- các thao tác mở terminal nhanh, ví dụ "Run Claude as account N".

Linh vật chạy trên thanh menu tốn khoảng 4% CPU; tắt trong **Preferences › Animate menu bar mascot**
nếu muốn.

### Đăng nhập tài khoản

**Sign In Again** hiện trên tài khoản cần đăng nhập lại; **Sign In New Account** để thêm tài khoản.
Việc đăng nhập chạy trong một cửa sổ riêng: có link đăng nhập (Open / Copy), ô nhập mã, và kết quả.

### Dashboard

Mở từ panel. Thanh bên chia thành các nhóm:

**Monitor (Theo dõi)**
- **Accounts** — thẻ từng tài khoản và bảng chi tiết bên phải: switch / force switch, alias,
  enable/disable, ngưỡng chuyển (threshold), độ ưu tiên (priority), đổi vị trí (move, swap), xóa, chạy
  Claude bằng tài khoản đó, các phiên đang chạy, đổi loài và màu linh vật. Có thể gom tài khoản vào
  nhóm (group).
- **Usage** — lịch sử dùng: token theo ngày, tài khoản, model và chi phí quy đổi theo giá API.
- **Sessions** — các phiên Claude Code đang chạy và tài khoản của chúng. Có thể **Continue** một phiên
  trên tài khoản khác khi tài khoản hiện tại hết quota.

**Automate (Tự động)**
- **Auto-switch** — bật/tắt tự động chuyển, xem nhật ký sự kiện trực tiếp.
- **Wake** — tự khởi động cửa sổ 5 giờ tiếp theo ngay khi cửa sổ cũ reset (bật riêng từng tài khoản,
  mặc định tắt), có giờ yên tĩnh và ngưỡng tuần để bỏ qua.
- **Mappings** — gán thư mục với tài khoản.

**Set up (Thiết lập)**
- **Profiles** — xem `~/.claude` hiện tại và các profile đã lưu, kèm cảnh báo (hook hỏng, secret để
  lộ, thiếu secret); lưu snapshot, xuất file, nhập file, xem trước kế hoạch áp dụng, áp dụng, hoàn
  tác lần áp dụng gần nhất.
- **Config** — mọi khóa cấu hình của `haryx ai config`.
- **Maintenance** — export/import tài khoản, nhập usage từ máy khác, credential chưa được nhận,
  nâng cấp, xóa toàn bộ dữ liệu.

**HaryX**
- **Team** — nhóm, thành viên, lời mời và tài khoản đã chia sẻ (xem mục 9).
- **HaryX account** — đăng nhập WeCoAp ID, đồng bộ, đồng ý (consent).
- **Preferences** — terminal mặc định (Terminal, iTerm2, Warp, Ghostty, kitty, WezTerm, Alacritty),
  shell, giao diện, thông báo, lệnh `haryx` trong terminal.
- **About & Updates** — phiên bản và cách cập nhật.

### Thông báo

Có thể bật/tắt từng loại: đã chuyển tài khoản, mức dùng 80% / 95% hoặc dự đoán sắp hết, cần đăng
nhập lại / đăng nhập sắp hết hạn / gói hết hạn, quota reset, phiên Claude kết thúc (≥ 1 phút), lỗi
auto-switch hoặc mọi tài khoản đều hết quota.

### Claude Desktop theo tài khoản (chỉ macOS)

Nút **Set Up / Open Desktop** trên thẻ tài khoản mở Claude Desktop với thư mục dữ liệu riêng của tài
khoản đó (`haryx ai desktop`). Tính năng này chưa có trên Windows.

---

## 5. App Windows

App nằm ở khay hệ thống (góc dưới bên phải). Biểu tượng khay không hiện số %, khác với macOS.

### Flyout

Bấm vào biểu tượng khay để mở flyout:

- mức dùng của tài khoản đang hoạt động;
- các tài khoản kế tiếp với nút **Use** / **Switch**;
- menu mở terminal nhanh.

### Dashboard

Các mục giống bản macOS: **Accounts**, **Usage**, **Sessions**, **Auto-switch**, **Wake**,
**Mappings**, **Profiles**, **Settings**, **Tools**, **Team**, **HaryX account**, **Preferences**,
**About & updates**. Cách dùng từng mục như mô tả ở phần macOS.

---

## 6. HaryX web

Địa chỉ: [haryx.wecoap.com/platform](https://haryx.wecoap.com/platform/). Web là tùy chọn và chỉ có
dữ liệu khi bạn đã bật đồng bộ (mục 7).

1. **Đăng nhập** bằng WeCoAp ID. Nếu trình duyệt đã đăng nhập WeCoAp, trang mở thẳng vào mà không cần
   chuyển hướng.
2. **Mở khóa** bằng **Sync passphrase** (cụm mật khẩu đồng bộ bạn đặt trên máy đầu tiên). Việc giải
   mã diễn ra trong trình duyệt; server không bao giờ thấy passphrase hay khóa.

Các mục:

| Mục | Nội dung | Cần mở khóa |
|---|---|---|
| **Accounts** | Mọi tài khoản và chỉ số 5 giờ / tuần mới nhất | Có |
| **Usage** | Báo cáo mức dùng theo ngày, tài khoản, model | Có |
| **Profiles** | Các setup profile đã đồng bộ | Có |
| **Team** | Nhóm, thành viên, lời mời (không có token) | Không |
| **Machines** | Các máy đã đăng nhập (tên, OS, phiên bản HaryX, lần cuối thấy) | Không |
| **Privacy** | Các consent đã cấp, rút consent, tải dữ liệu | Không |

Web chỉ để xem. Việc chuyển tài khoản, đăng nhập Claude, chạy phiên vẫn làm trên máy.

---

## 7. Đồng bộ giữa các máy (tùy chọn)

```sh
haryx login                  # đăng nhập WeCoAp ID trên trình duyệt (--no-browser khi qua SSH)
haryx account consent grant sync   # đồng ý cho phép đồng bộ
haryx sync unlock            # máy đầu tiên đặt sync passphrase; các máy sau nhập lại passphrase đó
haryx sync                   # đồng bộ
haryx sync profile push work # đẩy một setup profile (secret bị ẩn, không kèm lịch sử)
```

Trong app: **HaryX account** làm các bước trên bằng giao diện.

**Những gì được đồng bộ** (mã hóa đầu cuối, chỉ passphrase của bạn mở được): settings, tùy chọn app,
cài đặt tài khoản, tài khoản API-key và setup-token, setup profile, và tóm tắt mức dùng hàng tháng
của mỗi máy (token theo ngày, tài khoản, model; chỉ số 5h/7d — không có đường dẫn dự án, session id
hay nội dung hội thoại).

**Không bao giờ rời máy:** đăng nhập Claude qua trình duyệt và nội dung hội thoại. Mỗi máy tự đăng
nhập Claude; tài khoản có ở máy khác sẽ hiện ra để bạn đăng nhập trên máy này.

**Quyền riêng tư:**
- Hiện máy trên HaryX web là một consent riêng, tách khỏi đồng bộ.
- Rút consent sẽ xóa dữ liệu đó trên server.
- `haryx account export` tải về mọi dữ liệu server giữ về bạn.
- Server đặt tại Việt Nam (`sso.wecoap.com`, `haryx.wecoap.com`).

Nếu quên passphrase, dữ liệu đã đồng bộ không thể giải mã lại; hãy cất passphrase ở nơi an toàn.

---

## 8. Chuyển cấu hình Claude Code sang máy khác

```sh
haryx ai profile show                              # xem ~/.claude đang có gì, kèm cảnh báo
haryx ai profile export work.haryx-profile         # xuất file; secret bị ẩn
                                                   # (--secrets để mã hóa và giữ secret)
haryx ai profile import work work.haryx-profile --dry-run   # trên máy kia: xem trước thay đổi
haryx ai profile import work work.haryx-profile --apply     # áp dụng (có sao lưu trước)
haryx ai profile rollback                          # hoàn tác lần áp dụng gần nhất
```

Profile gồm settings, hooks, skills, agents, commands, rules, plugins, MCP servers, file memory, các
file khác trong `~/.claude` và lịch sử (`--no-history` để bỏ). Đăng nhập, file đã ký, toàn bộ
`~/.claude.json` và cache chỉ đưa vào khi bạn chọn. Mọi thứ có thể chạy code đều được liệt kê để bạn
xác nhận trước khi áp dụng.

Trong app: mục **Profiles** làm toàn bộ việc này bằng giao diện.

---

## 9. Tính năng nâng cao

### Tự động chuyển (auto-switch)

`haryx ai auto` (hoặc bật trong app) theo dõi tài khoản đang dùng; khi chạm ngưỡng, chuyển sang tài
khoản khác của bạn. Điều chỉnh:

```sh
haryx ai threshold 2 85      # tài khoản 2 chuyển đi khi đạt 85%
haryx ai priority 3 10       # ưu tiên tài khoản 3 (số lớn hơn được chọn trước)
haryx ai disable 4           # loại tài khoản 4 khỏi vòng xoay
```

Khi tài khoản hết quota, HaryX có thể đề nghị tiếp tục phiên đang chạy trên tài khoản khác
(`haryx ai sessions continue <pid>`).

### Wake

```sh
haryx ai wake on 2 work                                 # bật cho tài khoản 2 và "work" ('all' = mọi tài khoản)
haryx ai wake status
haryx ai wake config --quiet 01:00-06:00 --weekly-cap 85  # giờ yên tĩnh và ngưỡng tuần
haryx ai wake install                                   # macOS: cài tác vụ nền kiểm tra mỗi phút
```

Ngay khi cửa sổ 5 giờ reset, HaryX gửi một yêu cầu nhỏ nhất có thể để khởi động cửa sổ mới, nhờ đó
đồng hồ chạy trong lúc bạn vắng mặt. Bỏ qua khi cửa sổ đã tự bắt đầu, trong giờ yên tĩnh, và khi
mức dùng tuần đạt ngưỡng (mặc định 90%).

### Statusline của Claude Code

`haryx ai statusline install` hiện mức dùng trực tiếp và tên tài khoản ngay trên statusline của
Claude Code.

### Lịch sử mức dùng

```sh
haryx ai usage report    # token và chi phí quy đổi theo giá API, theo tài khoản/dự án/phiên/model/ngày
haryx ai usage quota     # chỉ số 5 giờ và tuần theo thời gian
haryx ai usage summary   # tuần này theo từng tài khoản: token, chi phí, số lần hết quota
```

Lịch sử đọc từ transcript của chính Claude Code và chỉ lưu trên máy này.

### Tài khoản token

`haryx ai add-token` đăng ký setup-token hoặc API key (dán token, hoặc `-` để đọc từ stdin).

### Nhóm (Team): chia sẻ tài khoản token

Admin của nhóm chia sẻ tài khoản **setup-token** hoặc **API key** cho thành viên. Tài khoản đăng nhập
bằng trình duyệt không bao giờ được chia sẻ. Token được mã hóa đầu-cuối tới khóa đồng bộ của từng thành
viên, nên server chỉ giữ bản mã. Cần bật đồng bộ trước (`haryx sync unlock`).

```sh
haryx team create Studio --label Hai           # tạo nhóm, bạn là admin
haryx team invite --email an@example.com       # mời qua email (bỏ --email để tạo link mã)
haryx team join <mã|link> --label An           # thành viên tham gia
haryx team approve An                          # admin duyệt (so fingerprint trước)
haryx team share work@example.com --to An      # chia sẻ (bỏ --to: cho cả nhóm)
haryx team unshare work@example.com            # ngừng chia sẻ
haryx team rotate work@example.com             # gửi token mới cho người đang giữ
```

- Tài khoản được chia sẻ hiện trên mọi máy của thành viên dưới dạng slot chỉ đọc, ghi
  "Shared by <tên> · <nhóm>", và biến mất ở lần sync kế tiếp khi bị ngừng chia sẻ hoặc thành viên bị xóa.
- Mọi máy trong nhóm dùng chung một lịch đọc mức dùng cho mỗi tài khoản chia sẻ, nên không nhân số
  request hay lỗi 429.
- Điều khoản của Anthropic coi tài khoản Pro/Max là cá nhân; dùng từ máy người khác có thể bị khóa.
  Chia sẻ setup token của Pro/Max cần xác nhận rủi ro (`--accept-risk`).
- Trong app: mục **Team** (đầu nhóm HaryX) và nút **Share** trên tài khoản token. Trên web: trang
  **Team** để quản lý thành viên và lời mời, và trang tham gia `/platform/join/<mã>`. Web không bao
  giờ xử lý token.

---

## 10. Xử lý sự cố

| Hiện tượng | Cách xử lý |
|---|---|
| Tài khoản báo "re-login needed" | `haryx ai login <số>` hoặc **Sign In Again** trong app. Kiểm tra không có cswap hay máy khác đang giữ cùng đăng nhập. |
| "usage unavailable" | Thường là tạm thời; bấm **Refresh** hoặc chờ lần đọc kế tiếp. |
| macOS không cho mở app | **System Settings › Privacy & Security › Open Anyway**. |
| Windows SmartScreen cảnh báo | **More info › Run anyway**, hoặc cài bằng lệnh PowerShell. |
| Không có lệnh `haryx` trong terminal | macOS: **Preferences › Terminal command**. Windows: cài bản CLI riêng. |
| Web không hiện tài khoản | Kiểm tra đã `haryx login`, cấp consent sync, chạy `haryx sync`, và mở khóa bằng đúng passphrase. |
| Kiểm tra tổng quát | `haryx ai doctor` |

Tài liệu tiếng Anh đầy đủ: [haryx.wecoap.com/docs](https://haryx.wecoap.com/docs/) và
[CLI reference](https://haryx.wecoap.com/docs/reference/).
