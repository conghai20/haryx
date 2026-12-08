import SwiftUI

// The settings page (DESIGN.md "Settings Row"), shared by every settings-style pane: one left-aligned
// column, sections under an SF Pro semibold heading, and one row per setting with its name and a
// one-line description on the left and its native control on the right, a 1 pt hairline between
// rows. It replaces the grouped Form's inset cards, which read as a System Settings clone in a wide
// window. Controls stay native (Toggle as a switch, Picker, Stepper); glass stays on buttons.

extension FormStyle where Self == TideFormStyle {
    /// The HaryX settings page: hairline rows in a left-aligned column.
    static var tide: TideFormStyle { TideFormStyle() }
}

struct TideFormStyle: FormStyle {
    func makeBody(configuration: Configuration) -> some View {
        VStack(alignment: .leading, spacing: 28) {
            ForEach(sections: configuration.content) { section in
                TideFormSection(section: section)
            }
        }
        .toggleStyle(SettingSwitchStyle())
        .labeledContentStyle(SettingRowStyle())
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 24)
        .padding(.vertical, 20)
    }
}

/// A section: its heading, its rows with a hairline above each, and its footer as a caption.
private struct TideFormSection: View {
    let section: SectionConfiguration

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if !section.header.isEmpty {
                section.header
                    .font(.headline)
                    .textCase(nil)
                    .foregroundStyle(.primary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.bottom, 6)
                    .accessibilityAddTraits(.isHeader)
            }
            ForEach(section.content) { row in
                VStack(alignment: .leading, spacing: 0) {
                    Divider()
                    row
                        .frame(maxWidth: .infinity, minHeight: 28, alignment: .leading)
                        .padding(.vertical, 8)
                }
            }
            if !section.footer.isEmpty {
                section.footer
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.top, 6)
            }
        }
    }
}

/// The left half of a row: the name, then any further text as a one-line secondary description.
struct SettingWords<Label: View>: View {
    @ViewBuilder let label: Label

    var body: some View {
        Group(subviews: label) { parts in
            VStack(alignment: .leading, spacing: 2) {
                if let name = parts.first { name }
                ForEach(parts.dropFirst()) { part in
                    part.font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// A Toggle as a settings row: words on the left, a switch on the right.
struct SettingSwitchStyle: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(alignment: .center, spacing: 16) {
            SettingWords { configuration.label }
            Toggle(configuration).labelsHidden().toggleStyle(.switch)
        }
    }
}

/// A LabeledContent as a settings row: words on the left, the control or value on the right.
struct SettingRowStyle: LabeledContentStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(alignment: .center, spacing: 16) {
            SettingWords { configuration.label }
            configuration.content
        }
    }
}

/// A picker, stepper, date picker or field as a settings row: `title` and an optional one-line
/// `caption` on the left, the control (its own label hidden) on the right.
struct SettingRow<Control: View>: View {
    let title: String
    var caption: String?
    /// A fixed width for a text field; pickers and steppers keep their natural size.
    var width: CGFloat?
    @ViewBuilder let control: Control

    init(_ title: String, caption: String? = nil, width: CGFloat? = nil, @ViewBuilder control: () -> Control) {
        self.title = title
        self.caption = caption
        self.width = width
        self.control = control()
    }

    var body: some View {
        LabeledContent {
            if let width {
                control.labelsHidden().frame(width: width)
            } else {
                control.labelsHidden().fixedSize()
            }
        } label: {
            Text(title)
            if let caption { Text(caption) }
        }
    }
}

/// A section's line of actions: the neutral ones first, then the destructive ones pushed to the far
/// end in red, so a reset or delete never sits between everyday buttons.
struct SettingActions<Neutral: View, Destructive: View>: View {
    @ViewBuilder let neutral: Neutral
    @ViewBuilder var destructive: Destructive

    var body: some View {
        HStack(spacing: 8) {
            neutral
            Spacer(minLength: 16)
            destructive
        }
    }
}

extension SettingActions where Destructive == EmptyView {
    init(@ViewBuilder neutral: () -> Neutral) {
        self.neutral = neutral()
        self.destructive = EmptyView()
    }
}

/// A destructive button in a settings page: red text on no fill, with the system's red tint.
struct DestructiveButtonStyle: ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(Brand.limit)
            .padding(.horizontal, 8)
            .padding(.vertical, 4)
            .background(Brand.limit.opacity(configuration.isPressed ? 0.16 : 0), in: .rect(cornerRadius: 6))
            .contentShape(.rect)
    }
}

extension ButtonStyle where Self == DestructiveButtonStyle {
    static var destructive: DestructiveButtonStyle { DestructiveButtonStyle() }
}
