//! Checks how the name a graphics driver gives is read.

use autobuild_core::graphics::Graphics;

#[test]
fn a_graphics_card_is_named_without_the_drivers_details() {
    for (said, name) in [
        ("NVIDIA GeForce RTX 4070/PCIe/SSE2", "NVIDIA GeForce RTX 4070"),
        ("AMD Radeon RX 6800 XT", "AMD Radeon RX 6800 XT"),
        ("AMD Radeon RX 6800 XT (radeonsi, navi21, LLVM 15.0.7, DRM 3.49, 6.1.0)", "AMD Radeon RX 6800 XT"),
        ("Mesa Intel(R) UHD Graphics 620 (KBL GT2)", "Intel UHD Graphics 620"),
        ("Mesa DRI Intel(R) HD Graphics 4000 (IVB GT2)", "Intel HD Graphics 4000"),
        ("Intel(R) Arc(TM) A770 Graphics", "Intel Arc A770 Graphics"),
        ("AMD Radeon(TM) Graphics", "AMD Radeon Graphics"),
        ("Apple M2", "Apple M2"),
        // Drawing that goes through another library names the card inside.
        ("D3D12 (NVIDIA GeForce RTX 3060)", "NVIDIA GeForce RTX 3060"),
        ("zink Vulkan 1.3(NVIDIA GeForce RTX 3060 (NVIDIA_PROPRIETARY))", "NVIDIA GeForce RTX 3060"),
        // A virtual machine that passes the drawing on to a real card.
        ("SVGA3D; build: RELEASE;  LLVM;", "SVGA3D; build: RELEASE; LLVM;"),
    ] {
        let g = Graphics::new(said);
        assert_eq!((g.name.as_str(), g.processor), (name, false), "{said}");
        assert_eq!(g.full, said.replace("  ", " "));
    }
}

#[test]
fn drawing_on_the_processor_is_recognised() {
    for said in [
        "llvmpipe (LLVM 20.1.2, 256 bits)",
        "softpipe",
        "Software Rasterizer",
        "Apple Software Renderer",
        "Google SwiftShader",
        "GDI Generic",
        "D3D12 (Microsoft Basic Render Driver)",
        "zink Vulkan 1.3(llvmpipe (LLVM 17.0.6, 256 bits) (LLVMPIPE))",
        "virgl (LLVMPIPE (LLVM 15.0.6, 256 bits))",
    ] {
        let g = Graphics::new(said);
        assert_eq!((g.name.as_str(), g.processor), ("Processor", true), "{said}");
        assert_eq!(g.full, said);
    }
}

#[test]
fn a_driver_that_says_nothing_useful_is_not_called_the_processor() {
    for said in ["", "  \n", "(R)", "/PCIe/SSE2", "D3D12 ()"] {
        let g = Graphics::new(said);
        assert_eq!((g.name.as_str(), g.processor), ("Unknown", false), "{said:?}");
    }
}

#[test]
fn a_name_stays_short_and_on_one_line() {
    let g = Graphics::new(&format!("Card\nwith\u{202e} {}", "ü".repeat(200)));
    assert!(g.name.starts_with("Card with ü") && g.name.chars().count() <= 60, "{}", g.name);
    assert!(!g.full.contains(['\n', '\u{202e}']) && g.full.chars().count() <= 200, "{}", g.full);
}
