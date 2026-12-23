plugins {
    id("com.android.library")
}

android {
    namespace = "dev.clak.kit"
    compileSdk = 36

    defaultConfig {
        minSdk = 29
    }

    buildFeatures {
        aidl = true
    }

    lint {
        targetSdk = 36
        warningsAsErrors = true
        disable += listOf("GradleDependency", "AndroidGradlePluginVersion", "NewerVersionAvailable")
    }
}

dependencies {
    testImplementation("junit:junit:4.13.2")
}
