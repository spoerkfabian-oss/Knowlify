plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "io.github.spoerkfabian.knowlify"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.spoerkfabian.knowlify"
        // The oldest Galaxy Tab S6 Lite was sold with Android 10.
        minSdk = 29
        targetSdk = 36
        // One more for every version that is given to someone.
        versionCode = 11
        versionName = "0.1.11"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        // Tablets are ARM; the emulator on a PC needs x86_64.
        ndk { abiFilters += providers.gradleProperty("emulatorAbi").getOrElse("arm64-v8a") }
    }
    buildTypes {
        // Installs beside the real app, so trying something out never touches notes.
        debug { applicationIdSuffix = ".pentest" }
    }
    buildFeatures { compose = true }
    lint {
        warningsAsErrors = true
        // New versions are taken on purpose, not whenever one appears.
        disable += setOf("AndroidGradlePluginVersion", "GradleDependency", "NewerVersionAvailable", "OldTargetApi")
        // Made for tablets, not for Chromebooks.
        disable += "ChromeOsAbiSupport"
    }
}

kotlin {
    jvmToolchain(21)
    compilerOptions { allWarningsAsErrors = true }
}

dependencies {
    implementation(project(":core"))
    implementation(platform("androidx.compose:compose-bom:2025.10.01"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.11.0")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.ink:ink-authoring:1.0.0")
    implementation("androidx.ink:ink-brush:1.0.0")
    implementation("androidx.ink:ink-geometry:1.0.0")
    implementation("androidx.ink:ink-rendering:1.0.0")
    implementation("androidx.ink:ink-strokes:1.0.0")
    implementation("androidx.input:input-motionprediction:1.0.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test:core:1.7.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
}
