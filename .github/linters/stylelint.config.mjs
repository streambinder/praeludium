export default {
  extends: ["stylelint-config-standard"],
  rules: {
    "no-descending-specificity": null,
    "import-notation": "string",
    "at-rule-no-unknown": [
      true,
      {
        ignoreAtRules: ["apply", "custom-variant", "theme", "utility"],
      },
    ],
    "at-rule-prelude-no-invalid": null,
    "declaration-empty-line-before": null,
    "property-no-vendor-prefix": [
      true,
      {
        ignoreProperties: [
          "-webkit-backdrop-filter",
          "-webkit-appearance",
          "backdrop-filter",
          "appearance",
        ],
      },
    ],
  },
};
