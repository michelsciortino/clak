plugins {
    id("com.android.library")
}

android {
    namespace = "mcp.android"
    compileSdk = 36

    defaultConfig {
        minSdk = 29
    }

    lint {
        targetSdk = 36
        warningsAsErrors = true
        disable += listOf("GradleDependency", "AndroidGradlePluginVersion", "NewerVersionAvailable")
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
    // Android's own is a stub outside a phone.
    testImplementation("org.json:json:20250517")
}
