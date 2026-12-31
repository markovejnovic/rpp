-- Formats this repo's Rust files on save, through rust-analyzer.

local root = vim.fs.dirname(debug.getinfo(1, "S").source:gsub("^@", ""))

vim.lsp.config("rust-analyzer", {
  settings = {
    ["rust-analyzer"] = {
      rustfmt = {
        extraArgs = {
          "+nightly", -- rustfmt.toml uses unstable knobs
          -- rust-analyzer silently drops the whole format when rustfmt exits 1,
          -- so one unbreakable long line would turn format on save off. These
          -- still fail `cargo +nightly fmt --check`.
          "--config",
          "error_on_line_overflow=false,error_on_unformatted=false",
        },
      },
    },
  },
})

vim.api.nvim_create_autocmd("BufWritePre", {
  group = vim.api.nvim_create_augroup("rpp_format", { clear = true }),
  pattern = root .. "/*.rs",
  callback = function(ev)
    vim.lsp.buf.format({
      bufnr = ev.buf,
      name = "rust-analyzer",
      timeout_ms = 2000,
    })
  end,
})
