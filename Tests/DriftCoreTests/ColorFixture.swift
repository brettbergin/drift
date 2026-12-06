import Foundation
@testable import DriftCore

/// Shorthands for the suites that are about colors. They hang off a
/// protocol the suites adopt so that names this short stay out of the
/// test target's global scope.
protocol ColorTesting {}

extension ColorTesting {
    /// 0xRRGGBB as a color.
    func rgb(_ hex: UInt32) -> RGBColor {
        color(hex)
    }
}

private func color(_ hex: UInt32) -> RGBColor {
    RGBColor(red: UInt8((hex >> 16) & 0xFF), green: UInt8((hex >> 8) & 0xFF), blue: UInt8(hex & 0xFF))
}

/// Catppuccin Mocha and Latte, for tests that need a known palette.
enum Catppuccin {
    static let mocha = ThemeColors(
        background: color(0x1E1E2E),
        foreground: color(0xCDD6F4),
        palette: [
            0x45475A, 0xF38BA8, 0xA6E3A1, 0xF9E2AF, 0x89B4FA, 0xF5C2E7, 0x94E2D5, 0xBAC2DE,
            0x585B70, 0xF7AEC2, 0xC2ECBF, 0xFCD682, 0xAECCFC, 0xF398DA, 0xB1EAE1, 0xA6ADC8,
        ].map(color),
        cursor: color(0xF5E0DC),
        selectionBackground: color(0xF5E0DC),
        selectionForeground: color(0x1E1E2E)
    )

    static let latte = ThemeColors(
        background: color(0xEFF1F5),
        foreground: color(0x4C4F69),
        palette: [
            0xBCC0CC, 0xD20F39, 0x40A02B, 0xDF8E1D, 0x1E66F5, 0xEA76CB, 0x179299, 0x5C5F77,
            0xACB0BE, 0xE7103F, 0x46B02F, 0xE49931, 0x3878F6, 0xEF95D7, 0x19A1A8, 0x6C6F85,
        ].map(color),
        cursor: color(0xDC8A78),
        selectionBackground: color(0xDC8A78),
        selectionForeground: color(0xEFF1F5)
    )
}

/// The colors a scheme has for whatever it does not set.
enum PlainColors {
    static let background = color(0x282C34)
    static let foreground = color(0xFFFFFF)
    static let palette: [RGBColor] = [
        0x1D1F21, 0xCC6666, 0xB5BD68, 0xF0C674, 0x81A2BE, 0xB294BB, 0x8ABEB7, 0xC5C8C6,
        0x666666, 0xD54E53, 0xB9CA4A, 0xE7C547, 0x7AA6DA, 0xC397D8, 0x70C0B1, 0xEAEAEA,
    ].map(color)
}
