plugins {
    id("com.android.application")
}

android {
    namespace = "dev.clak.sample"
    compileSdk = 36

    defaultConfig {
        applicationId = "dev.clak.sample"
        minSdk = 29
        targetSdk = 36
        versionCode = providers.gradleProperty("clakBuild").map(String::toInt).getOrElse(1)
        versionName = "1"
    }

    lint {
        warningsAsErrors = true
        disable += listOf("GradleDependency", "AndroidGradlePluginVersion", "OldTargetApi", "NewerVersionAvailable")
    }
}

dependencies {
    implementation(project(":mcp"))
}
