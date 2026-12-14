buildscript {
    repositories {
        google()
        mavenCentral()
    }
    dependencies {
        classpath("com.android.tools.build:gradle:9.5.2")
        classpath("org.jetbrains.kotlin:kotlin-gradle-plugin:2.2.10")
    }
}

allprojects {
    repositories {
        google()
        mavenCentral()
        maven { url = uri("https://jitpack.io") }
    }
}

tasks.register("clean").configure {
    delete("build")
}

// Keep SpotMel Dev (.dev) debug suffix on :app even if Tauri regenerates app/build.gradle.kts.
project(":app") {
    plugins.withId("com.android.application") {
        extensions.configure(com.android.build.api.dsl.ApplicationExtension::class.java) {
            buildTypes.getByName("debug") {
                if (applicationIdSuffix.isNullOrBlank()) {
                    applicationIdSuffix = ".dev"
                }
            }
        }
    }
}

