import SwiftUI
import PebrelCore

struct OnboardingView: View {
    let hostIcons: HostIconCatalog
    let onComputer: () -> Void
    let onSshHost: () -> Void
    let onLater: () -> Void
    @Environment(\.pebrelPalette) private var palette

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    brandMark
                        .padding(.top, 18)

                    Text(L10n.t("先连接什么？", "What would you like to connect first?"))
                        .font(.title.weight(.semibold))
                        .foregroundStyle(Color(rgb: palette.foreground))
                        .padding(.top, 24)
                        .accessibilityAddTraits(.isHeader)

                    Text(L10n.t("之后可以随时从首页添加连接。", "You can add more connections from the home screen anytime."))
                        .font(.subheadline)
                        .foregroundStyle(Color(rgb: palette.muted))
                        .padding(.top, 8)

                    VStack(spacing: 0) {
                        onboardingRow(
                            title: L10n.t("我的电脑", "My computer"),
                            subtitle: L10n.t("跟进 Pebrel 桌面端的终端和 Agent", "Follow terminals and agents in Pebrel desktop"),
                            identifier: "onboarding.computer",
                            action: onComputer
                        ) {
                            Image(systemName: "desktopcomputer")
                                .font(.system(size: 19, weight: .medium))
                                .foregroundStyle(Color(rgb: palette.accent))
                        }
                    }
                    .pebrelCardSurface(palette, cornerRadius: 18)
                    .padding(.top, 26)

                    Text(L10n.t("其他方式", "Other ways"))
                        .font(.footnote.weight(.medium))
                        .foregroundStyle(Color(rgb: palette.muted))
                        .padding(.leading, 4)
                        .padding(.top, 28)
                        .padding(.bottom, 8)
                        .accessibilityAddTraits(.isHeader)

                    // Intentionally omits local phone terminal: iOS forbids local fork/exec shells.
                    VStack(spacing: 0) {
                        onboardingRow(
                            title: L10n.t("SSH 主机", "SSH host"),
                            subtitle: L10n.addSshHostHint,
                            identifier: "onboarding.ssh",
                            action: onSshHost
                        ) {
                            HostSymbolView(
                                iconID: HostIconCatalog.defaultID,
                                catalog: hostIcons,
                                size: 20,
                                tint: Color(rgb: palette.muted)
                            )
                        }
                    }
                    .pebrelCardSurface(palette, cornerRadius: 18)
                }
                .padding(.horizontal, 24)
                .padding(.bottom, 24)
            }

            Button(action: onLater) {
                Text(L10n.t("以后再说", "Maybe later"))
                    .font(.subheadline.weight(.medium))
                    .foregroundStyle(Color(rgb: palette.accent))
                    .frame(maxWidth: .infinity)
                    .frame(minHeight: 48)
            }
            .buttonStyle(.plain)
            .padding(.horizontal, 24)
            .padding(.top, 4)
            .padding(.bottom, 18)
            .accessibilityIdentifier("onboarding.later")
        }
        .background(Color(rgb: palette.pageBackground).ignoresSafeArea())
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("screen.onboarding")
    }

    @ViewBuilder
    private var brandMark: some View {
        if UIImage(named: "PebrelLogo") != nil {
            Image("PebrelLogo")
                .resizable()
                .scaledToFit()
                .frame(width: 44, height: 44)
                .clipShape(RoundedRectangle(cornerRadius: 12, style: .continuous))
                .accessibilityHidden(true)
        } else {
            Image(systemName: "terminal.fill")
                .font(.system(size: 22, weight: .semibold))
                .foregroundStyle(Color(rgb: palette.accent))
                .frame(width: 44, height: 44)
                .background(Color(rgb: palette.selected), in: RoundedRectangle(cornerRadius: 12, style: .continuous))
                .accessibilityHidden(true)
        }
    }

    private func onboardingRow<Leading: View>(
        title: String,
        subtitle: String,
        identifier: String,
        action: @escaping () -> Void,
        @ViewBuilder icon: () -> Leading
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 14) {
                icon()
                    .frame(width: 36, height: 36)
                    .background(Color(rgb: palette.selected, opacity: 0.72), in: RoundedRectangle(cornerRadius: 10, style: .continuous))

                VStack(alignment: .leading, spacing: 3) {
                    Text(title)
                        .font(.body.weight(.medium))
                        .foregroundStyle(Color(rgb: palette.foreground))
                        .multilineTextAlignment(.leading)
                    Text(subtitle)
                        .font(.caption)
                        .foregroundStyle(Color(rgb: palette.muted))
                        .multilineTextAlignment(.leading)
                }

                Spacer(minLength: 8)

                Image(systemName: "chevron.right")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(Color(rgb: palette.muted))
            }
            .padding(.horizontal, 16)
            .padding(.vertical, 14)
            .frame(minHeight: 72)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(identifier)
    }
}
