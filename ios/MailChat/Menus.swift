import SwiftUI

/// One line of a card menu: an icon and a label, a switch, or a line between groups.
struct MenuItem: Identifiable {
    let id = UUID()
    var icon = ""
    var title = ""
    var destructive = false
    /// A switch on the right instead of an action; the menu stays open.
    var toggle: Binding<Bool>?
    var divider = false
    var action: () -> Void = {}

    static var line: MenuItem { MenuItem(divider: true) }
}

/// The white menu card of the mockup (home "…", reader "…"): 46pt rows, the icon at 16, the
/// label at 48. A tap runs the action, then closes the menu.
struct CardMenu: View {
    @Environment(\.pal) private var pal
    let items: [MenuItem]
    var width: CGFloat = 260
    let close: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            ForEach(items) { item in
                if item.divider {
                    Rectangle().fill(pal.faint).frame(height: 1).padding(.vertical, 4)
                } else if let on = item.toggle {
                    HStack(spacing: 12) {
                        icon(item)
                        Text(item.title).font(.system(size: 16)).foregroundStyle(pal.ink)
                        Spacer(minLength: 8)
                        Toggle("", isOn: on).labelsHidden().tint(pal.green)
                    }
                    .padding(.leading, 16).padding(.trailing, 16).frame(height: 46)
                } else {
                    Button { close(); item.action() } label: {
                        HStack(spacing: 12) {
                            icon(item)
                            Text(item.title).font(.system(size: 16)).foregroundStyle(item.destructive ? pal.red : pal.ink)
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, 16).frame(height: 46).contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            }
        }
        .padding(.vertical, 6)
        .frame(width: width)
        .background(pal.card, in: RoundedRectangle(cornerRadius: 18))
        .menuShadow(pal)
    }

    private func icon(_ item: MenuItem) -> some View {
        Image(systemName: item.icon).font(.system(size: 17)).foregroundStyle(item.destructive ? pal.red : pal.ink)
            .frame(width: 20, height: 20)
    }
}

/// Chips that wrap onto the next line, as in the To field.
struct Flow: Layout {
    var spacing: CGFloat = 6
    /// The last subview (the To text field) takes what is left of its line.
    var fillLast = false

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache _: inout ()) -> CGSize {
        let rows = arrange(proposal.width ?? .infinity, subviews)
        return CGSize(width: proposal.width ?? rows.width, height: rows.height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache _: inout ()) {
        let rows = arrange(bounds.width, subviews)
        for (i, p) in rows.points.enumerated() {
            subviews[i].place(at: CGPoint(x: bounds.minX + p.x, y: bounds.minY + p.y), proposal: ProposedViewSize(rows.sizes[i]))
        }
    }

    /// Where each subview goes.
    private func arrange(_ width: CGFloat, _ subviews: Subviews) -> (points: [CGPoint], sizes: [CGSize], width: CGFloat, height: CGFloat) {
        var points: [CGPoint] = [], sizes: [CGSize] = []
        var x: CGFloat = 0, y: CGFloat = 0, line: CGFloat = 0, widest: CGFloat = 0
        for (i, v) in subviews.enumerated() {
            var s = v.sizeThatFits(.unspecified)
            s.width = min(s.width, width)
            let last = fillLast && width.isFinite && i == subviews.count - 1
            if last { s.width = max(width - x, 60) }
            if x > 0 && x + s.width > width {
                x = 0
                y += line + spacing
                line = 0
                if last { s.width = width }
            }
            points.append(CGPoint(x: x, y: y))
            sizes.append(s)
            x += s.width + spacing
            line = max(line, s.height)
            widest = max(widest, x)
        }
        return (points, sizes, widest, y + line)
    }
}

/// A row of the mockup's Settings cards: a bare 20pt icon, the title, a value, a chevron.
struct PlainRow: View {
    @Environment(\.pal) private var pal
    let icon: String
    let title: String
    var value: String?
    var chevron = true

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: icon).font(.system(size: 17)).foregroundStyle(pal.ink).frame(width: 20, height: 20)
            Text(title).font(.system(size: 16)).foregroundStyle(pal.ink).lineLimit(1)
            Spacer(minLength: 8)
            if let value { Text(value).font(.system(size: 15)).foregroundStyle(pal.muted) }
            if chevron { Image(systemName: "chevron.right").font(.system(size: 13, weight: .semibold)).foregroundStyle(pal.muted).frame(width: 16) }
        }
        .padding(.horizontal, 16).frame(height: 46)
        .contentShape(Rectangle())
    }
}

/// The 1pt line between PlainRows, from the title to the card's edge.
struct RowLine: View {
    @Environment(\.pal) private var pal
    var body: some View { Rectangle().fill(pal.faint).frame(height: 1).padding(.leading, 48) }
}

/// A white card with the mockup's radius and shadow.
struct Card<C: View>: View {
    @Environment(\.pal) private var pal
    var radius: CGFloat = 22
    @ViewBuilder let content: C
    var body: some View {
        VStack(spacing: 0) { content }
            .background(pal.card, in: RoundedRectangle(cornerRadius: radius))
            .cardShadow(pal)
    }
}

/// The small grey heads of the mockup ("COMMANDS", "MESSAGES FROM THEM").
struct SmallHead: View {
    @Environment(\.pal) private var pal
    let text: String
    var body: some View {
        Text(text.uppercased()).font(.system(size: 12.5, weight: .semibold)).foregroundStyle(pal.muted)
            .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// The white card behind list rows: rounded only at its two ends, so rows make one card.
struct ListCard: View {
    @Environment(\.pal) private var pal
    let first: Bool
    let last: Bool
    var body: some View {
        UnevenRoundedRectangle(topLeadingRadius: first ? 22 : 0, bottomLeadingRadius: last ? 22 : 0,
                               bottomTrailingRadius: last ? 22 : 0, topTrailingRadius: first ? 22 : 0)
            .fill(pal.card)
    }
}
