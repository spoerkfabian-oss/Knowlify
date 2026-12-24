plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

val abi = providers.gradleProperty("emulatorAbi").getOrElse("arm64-v8a")
val rustTarget = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android").getValue(abi)
val repository: Directory = rootProject.layout.projectDirectory.dir("..")
val libraries = layout.buildDirectory.dir("rust/$abi")
val bindings = layout.buildDirectory.dir("bindings")

/** Builds knowlify-core and its bridge for the tablet. Cargo itself knows what is up to date. */
val buildRust = tasks.register<Exec>("buildRust") {
    workingDir(repository)
    commandLine(
        "cargo", "ndk", "--target", abi, "--platform", "29", "--output-dir", libraries.get().asFile.path,
        "build", "--locked", "--release", "-p", "knowlify-mobile",
    )
}

/** Writes the Kotlin side of the bridge from what is in the library. */
val writeBindings = tasks.register<Exec>("writeBindings") {
    dependsOn(buildRust)
    workingDir(repository)
    commandLine(
        "cargo", "run", "--locked", "-p", "knowlify-mobile", "--features", "bindgen", "--bin", "uniffi-bindgen", "--",
        "generate", "target/$rustTarget/release/libknowlify_mobile.so",
        "--language", "kotlin", "--no-format", "--out-dir", bindings.get().asFile.path,
    )
}

android {
    namespace = "io.github.spoerkfabian.knowlify.core"
    compileSdk = 36
    defaultConfig {
        minSdk = 29
        consumerProguardFiles("consumer-rules.pro")
    }
    sourceSets["main"].jniLibs.srcDir(libraries)
    sourceSets["main"].kotlin.srcDir(bindings)
}

kotlin { jvmToolchain(21) }

tasks.named("preBuild") { dependsOn(writeBindings) }

dependencies {
    implementation("net.java.dev.jna:jna:5.18.1@aar")
}
