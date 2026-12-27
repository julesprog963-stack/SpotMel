package com.spotmel.app

import com.google.android.gms.tasks.Tasks
import com.google.mlkit.common.model.DownloadConditions
import com.google.mlkit.nl.languageid.LanguageIdentification
import com.google.mlkit.nl.translate.TranslateLanguage
import com.google.mlkit.nl.translate.Translation
import com.google.mlkit.nl.translate.TranslatorOptions
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.TimeUnit

internal object SpotMelLyricsTranslator {
    fun translateBatch(linesJson: String, targetLang: String): String {
        return runCatching {
            val input = JSONArray(linesJson)
            val lines = ArrayList<String>(input.length())
            for (i in 0 until input.length()) {
                lines.add(input.optString(i, ""))
            }
            if (lines.isEmpty()) {
                return@runCatching JSONObject()
                    .put("ok", true)
                    .put("sameLanguage", true)
                    .put("lines", JSONArray())
                    .toString()
            }

            val dstCode = TranslateLanguage.fromLanguageTag(targetLang)
                ?: return@runCatching JSONObject()
                    .put("ok", false)
                    .put("error", "UNSUPPORTED")
                    .toString()

            val sample = lines.joinToString("\n").take(600)
            val langClient = LanguageIdentification.getClient()
            val identified = try {
                Tasks.await(langClient.identifyLanguage(sample), 8, TimeUnit.SECONDS)
            } finally {
                langClient.close()
            }

            val srcCode = if (identified == "und") {
                if (dstCode != TranslateLanguage.ENGLISH) TranslateLanguage.ENGLISH else null
            } else {
                TranslateLanguage.fromLanguageTag(identified)
            } ?: return@runCatching JSONObject()
                .put("ok", false)
                .put("error", "UNSUPPORTED")
                .toString()

            if (srcCode == dstCode) {
                return@runCatching JSONObject()
                    .put("ok", true)
                    .put("detectedLang", srcCode)
                    .put("sameLanguage", true)
                    .put("lines", JSONArray())
                    .toString()
            }

            val options = TranslatorOptions.Builder()
                .setSourceLanguage(srcCode)
                .setTargetLanguage(dstCode)
                .build()
            val translator = Translation.getClient(options)
            val outLines = JSONArray()
            try {
                Tasks.await(
                    translator.downloadModelIfNeeded(DownloadConditions.Builder().build()),
                    60,
                    TimeUnit.SECONDS
                )
                for (line in lines) {
                    val tr = Tasks.await(translator.translate(line), 15, TimeUnit.SECONDS)
                    outLines.put(tr)
                }
            } finally {
                translator.close()
            }

            JSONObject()
                .put("ok", true)
                .put("detectedLang", srcCode)
                .put("sameLanguage", false)
                .put("lines", outLines)
                .toString()
        }.getOrElse { err ->
            JSONObject()
                .put("ok", false)
                .put("error", err.message ?: "MLKIT_ERROR")
                .toString()
        }
    }
}
