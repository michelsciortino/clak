import javax.inject.Inject

plugins {
    id("com.android.application")
}

/** The oldest Android the app runs on, and the API level its native library is linked for. */
val oldestAndroid = 29
val ndk = "30.0.16248370"

// The version is the workspace's, in the root Cargo.toml.
val clakVersion = providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.toml"))
    .asText.map { Regex("""(?m)^version = "([^"]+)"""").find(it)!!.groupValues[1] }

android {
    namespace = "dev.clak.android"
    compileSdk = 36
    ndkVersion = ndk

    defaultConfig {
        applicationId = "dev.clak.android"
        minSdk = oldestAndroid
        targetSdk = 36
        versionCode = providers.gradleProperty("clakBuild").map(String::toInt).getOrElse(1)
        versionName = clakVersion.get()
    }

    // Clak's key, for a release: the phones accept an update only if it has the same one. Without
    // it a release build isn't signed, and can't be installed.
    val keystore = providers.environmentVariable("CLAK_ANDROID_KEYSTORE").orNull
    val keystorePassword = providers.environmentVariable("CLAK_ANDROID_KEYSTORE_PASSWORD").orNull
    if (!keystore.isNullOrEmpty()) {
        signingConfigs.create("release") {
            storeFile = file(keystore)
            storePassword = keystorePassword
            keyAlias = "clak"
            keyPassword = keystorePassword
        }
    }

    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release")
        }
        debug {
            // Next to a released one on the same phone.
            applicationIdSuffix = ".debug"
        }
    }

    testOptions {
        unitTests {
            isIncludeAndroidResources = true
        }
    }

    lint {
        warningsAsErrors = true
        // New versions of the tools come out between a build and the next.
        disable += listOf("GradleDependency", "AndroidGradlePluginVersion", "OldTargetApi", "NewerVersionAvailable")
    }
}

/** Builds crates/clak-android for the phones (arm64) and the emulator (x86_64). */
abstract class CargoBuild @Inject constructor(private val exec: ExecOperations) : DefaultTask() {
    @get:Internal
    abstract val workspace: DirectoryProperty

    @get:Internal
    abstract val ndk: DirectoryProperty

    @get:Input
    abstract val api: Property<Int>

    @get:OutputDirectory
    abstract val libraries: DirectoryProperty

    init {
        // Cargo knows better than Gradle what has changed.
        outputs.upToDateWhen { false }
    }

    @TaskAction
    fun build() {
        val host = with(System.getProperty("os.name").lowercase()) {
            when {
                startsWith("windows") -> "windows-x86_64"
                startsWith("mac") -> "darwin-x86_64"
                else -> "linux-x86_64"
            }
        }
        val exe = if (host.startsWith("windows")) ".exe" else ""
        val script = if (host.startsWith("windows")) ".cmd" else ""
        val tools = ndk.get().asFile.resolve("toolchains/llvm/prebuilt/$host/bin")
        val root = workspace.get().asFile
        val target = root.resolve("target/android")
        for ((abi, triple) in mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")) {
            val variable = "CARGO_TARGET_${triple.uppercase().replace('-', '_')}_LINKER"
            exec.exec {
                workingDir = root
                val clang = tools.resolve("$triple${api.get()}-clang$script").path
                environment(variable, clang)
                // Some crates (ring) have C and assembly of their own.
                environment("CC_${triple.replace('-', '_')}", clang)
                environment("AR_${triple.replace('-', '_')}", tools.resolve("llvm-ar$exe").path)
                environment("CARGO_TARGET_DIR", target.path)
                commandLine("cargo", "build", "--locked", "--release", "--lib", "-p", "clak-android", "--target", triple)
            }
            target.resolve("$triple/release/libclak_android.so")
                .copyTo(libraries.get().asFile.resolve("$abi/libclak_android.so"), overwrite = true)
        }
    }
}

val cargoBuild = tasks.register<CargoBuild>("cargoBuild") {
    workspace = rootProject.layout.projectDirectory.dir("..")
    ndk = androidComponents.sdkComponents.ndkDirectory
    api = oldestAndroid
    libraries = layout.buildDirectory.dir("cargo")
}

androidComponents {
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoBuild, CargoBuild::libraries)
    }
}

// The Android the pages are tested on. Robolectric would download it by itself while the tests run,
// and fail them at the first error of the network: Gradle tries again, and caches it.
val simulatedAndroid = configurations.create("simulatedAndroid") { isTransitive = false }
val simulator = tasks.register<Sync>("simulator") {
    from(simulatedAndroid)
    into(layout.buildDirectory.dir("simulator"))
}
tasks.withType<Test>().configureEach {
    inputs.files(simulator)
    systemProperty("robolectric.offline", "true")
    systemProperty("robolectric.dependency.dir", layout.buildDirectory.dir("simulator").get().asFile.path)
}

dependencies {
    // The version of Robolectric's for the sdk in PagesTest.
    simulatedAndroid("org.robolectric:android-all-instrumented:15-robolectric-13954326-i7")
    implementation(project(":kit"))
    implementation(project(":mcp"))
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.16")
}
