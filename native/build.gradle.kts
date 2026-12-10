plugins {
    java
}

group = rootProject.group
version = rootProject.version

base {
    archivesName = "liquidbounce-wry-native"
}

repositories {
    mavenCentral()
}

sourceSets.main {
    java.setSrcDirs(listOf("java"))
    resources.setSrcDirs(listOf("resources"))
}

dependencies {
    compileOnly(libs.jspecify)
}

java {
    toolchain {
        languageVersion = JavaLanguageVersion.of(libs.versions.jdk.get().toInt())
    }
}

tasks.withType<JavaCompile>().configureEach {
    options.encoding = "UTF-8"
    options.release = libs.versions.jdk.get().toInt()
}

// The native library goes into the jar under natives/<os>-<arch>/. CI builds it for every platform and passes the
// directory with -Pnatives=<dir>; without it, the library is built with cargo for this machine only.
val nativesDir = providers.gradleProperty("natives").map { rootProject.file(it) }
val hostPlatform = run {
    val os = System.getProperty("os.name").lowercase()
    val arch = when (System.getProperty("os.arch")) {
        "amd64", "x86_64" -> "x64"
        "aarch64", "arm64" -> "arm64"
        else -> System.getProperty("os.arch")
    }
    when {
        os.contains("win") -> "windows-$arch"
        os.contains("mac") -> "macos-$arch"
        else -> "linux-$arch"
    }
}
val nativeLibrary = when {
    hostPlatform.startsWith("windows") -> "liquidbounce_wry.dll"
    hostPlatform.startsWith("macos") -> "libliquidbounce_wry.dylib"
    else -> "libliquidbounce_wry.so"
}

val cargoBuild = tasks.register<Exec>("cargoBuild") {
    description = "Builds the native library for this machine."
    onlyIf { !nativesDir.isPresent }
    commandLine("cargo", "build", "--release")
    inputs.dir("src")
    inputs.files("Cargo.toml", "Cargo.lock")
    outputs.file("target/release/$nativeLibrary")
}

val collectNatives = tasks.register<Sync>("collectNatives") {
    dependsOn(cargoBuild)
    into(layout.buildDirectory.dir("natives"))
    if (nativesDir.isPresent) {
        from(nativesDir)
    } else {
        from("target/release/$nativeLibrary") { into(hostPlatform) }
    }
}

tasks.processResources {
    val modVersion = version.toString()
    inputs.property("version", modVersion)
    filesMatching("fabric.mod.json") {
        expand("version" to modVersion)
    }
    from(collectNatives) { into("natives") }
}

tasks.jar {
    from(rootProject.file("LICENSE")) {
        rename { "${it}_${base.archivesName.get()}" }
    }
    manifest {
        attributes("ModLoader-Resident" to "true")
    }
}
